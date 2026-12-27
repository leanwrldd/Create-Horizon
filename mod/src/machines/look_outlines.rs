//! What Create outlines for the tool in the hand and the block it points at: with a Wrench a Mechanical Arm's points
//! (`ArmInteractionPointHandler.checkForWrench`), a chassis' range (`ChassisRangeDisplay`), the end of a girder it would
//! toggle (`GirderWrenchBehavior.tick`), the edge of a Mechanical Crafter (`EdgeInteractionRenderer`), where a Frogport or
//! Postbox is linked to (`PackagePortTargetSelectionHandler.tick`) and a Weighted Ejector's target (`EjectorTargetHandler`);
//! with a Weighted Ejector or a Postbox the target picked and whether it works from here; with a tuned Stock Link (or
//! another block of a network) the network's blocks near the player (`LogisticallyLinkedClientHandler`).
//!
//! The numbers are in the rules of each machine; `outliner.rs` shows them. `super_glue.rs`, `arm_select.rs`,
//! `display_link_select.rs` and `large_water_wheel.rs` show their own.
//!
//! Known differences from Create, for the README:
//! - A crafter's edge is a frame on the face, not Create's icon, and its hint is a line over the hotbar.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use create_kinetics::rules::contraption::{MAX_CHASSIS_RANGE, State, chassis_targets};
use create_kinetics::rules::outliner::{Outline, Texture, slot_of};
use create_kinetics::rules::{chassis, crafter, girder, outliner as rules, weighted_ejector as ejector};
use create_kinetics::Pos;

use crate::compat::{Hooks, Host, ItemStack, NativeServerPlayer, PlayerTickEvent, state_text};
use super::contraption::HostWorld;
use super::outliner::{self, Looked, dust, hint, looked_at, round_block, show};
use super::{arm, chassis as chassis_block, crafter as crafter_block, factory_gauge, frogport, girder as girder_block, logistics, train_mail};
use super::weighted_ejector as ejector_block;
use crate::util;

struct Look;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Look)
}

/// `0x9ede73` and `0xff7171`: it works from here, or not.
const VALID: u32 = 0x9E_DE73;
const INVALID: u32 = 0xFF_7171;
/// `drawOutline`: the ejector's target.
const TARGET: u32 = 0xFF_CB74;
/// `LogisticallyLinkedClientHandler`: the two colours a network blinks between.
const NETWORK: [u32; 2] = [0x70_8DAD, 0x90_ADCD];

const GROUPS: [&str; 6] = ["arm_points", "girder", "edge", "port", "ejector", "network"];
type Groups = BTreeMap<&'static str, Vec<Outline>>;

impl Hooks for Look {
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else { return };
        let held = host.held_stack(player.uuid);
        let item = held.as_ref().map_or("", |stack| &*stack.item);
        let mut groups = Groups::new();
        if item == util::WRENCH {
            if let Some(look) = looked_at(&*host, &player) {
                wrench(host, &player, &look, &mut groups);
            }
        } else if item == ejector_block::ID {
            if let Some(target) = ejector_block::selection(player.uuid) {
                let at = looked_at(&*host, &player).map(|look| util::add(look.pos, look.face.normal()));
                show_ejector(host, player.uuid, at, target, &mut groups);
            }
        } else if let Some(stack) = held.as_ref().filter(|_| logistics::is_linked_item(item)) {
            network(&*host, &player, stack, &mut groups);
        } else if super::postbox::is_postbox(item)
            && let Some(station) = train_mail::selection(&*host, player.uuid)
        {
            postbox(host, &player, util::centre(station), &mut groups);
        }
        if item != ejector_block::ID {
            ejector_block::forget_selection(player.uuid);
        }
        chassis_range(host, player.uuid, item == util::WRENCH);
        for group in GROUPS {
            show(host, player.uuid, group, groups.remove(group).unwrap_or_default());
        }
    }
}

fn wrench(host: &mut dyn Host, player: &NativeServerPlayer, look: &Looked, groups: &mut Groups) {
    let pos = look.pos;
    match look.block.as_str() {
        arm::ID => {
            let points = arm::points_at(&*host, pos);
            groups.insert("arm_points", points.iter().filter_map(|p| round_block(&*host, p.pos, p.mode.color())).collect());
        }
        girder::GIRDER if !player.sneaking => {
            if let Some((dir, action)) = girder_block::wrench_target(&*host, pos, look.at) {
                let (low, high) = girder::wrench_box(pos, dir, action);
                groups.insert("girder", vec![Outline::around(0, low, high, 0x7F_7F7F, 1.0 / 32.0)]);
            }
        }
        crafter_block::ID if !player.sneaking => edge(host, player.uuid, look, groups),
        ejector_block::ID => {
            if let Some(target) = ejector_block::target_of(&*host, pos) {
                show_ejector(host, player.uuid, Some(pos), target, groups);
            }
        }
        block if chassis::is_chassis(block) => {
            let dimension = host.dimension().to_owned();
            // A group stays shown while Ctrl is let go off it, until a chassis alone is looked at.
            let group = ctrl().contains(&player.uuid);
            let mut ranges = ranges();
            let picked = ranges.get(&player.uuid).filter(|range| range.chassis == pos).and_then(|range| range.picked);
            ranges.insert(player.uuid, Range { dimension, chassis: pos, group, picked, ticks: RANGE_TICKS });
        }
        block => {
            let target = if block == frogport::ID { frogport::target_point(&*host, pos) } else { train_mail::target_point(&*host, pos) };
            if let Some(target) = target {
                stream(host, player.uuid, bottom(pos), target, VALID);
                groups.insert("port", vec![point(target, VALID)]);
            }
        }
    }
}

/// `EdgeInteractionRenderer.tick`.
fn edge(host: &mut dyn Host, uuid: u128, look: &Looked, groups: &mut Groups) {
    let Some(direction) = crafter_block::edge_at(&*host, look.pos, look.face, look.at) else { return };
    let (mut low, mut high) = crafter::edge_box(look.pos, direction);
    let axis = look.face.axis().index();
    let plane = f64::from(look.pos[axis]) + if look.face.sign() > 0 { 1.0 } else { 0.0 };
    (low[axis], high[axis]) = (plane, plane);
    groups.insert("edge", vec![Outline::around(0, low, high, 0xFF_FFFF, 1.0 / 32.0)]);
    if crafter_block::joined(&*host, look.pos, direction) {
        hint(host, uuid, "create.logistics.crafter.click_to_separate", "Click to separate these crafters", 0xFF_FFFF);
    } else {
        hint(host, uuid, "create.logistics.crafter.click_to_merge", "Click to join these crafters", 0xFF_FFFF);
    }
}

/// `EjectorTargetHandler.drawOutline` and `drawArc`, for an ejector at `at`.
fn show_ejector(host: &mut dyn Host, uuid: u128, at: Option<Pos>, target: Pos, groups: &mut Groups) {
    let mut outlines: Vec<Outline> = round_block(&*host, target, TARGET).into_iter().map(|o| Outline { id: 0, ..o }).collect();
    if let Some(preview) = at.and_then(|at| ejector::preview(at, target, ejector::MAX_DISTANCE)) {
        let (low, high) = preview.square();
        outlines.push(Outline::around(1, low, high, preview.colour(), 1.0 / 16.0).chasing());
        let now = util::game_time(&*host);
        if now % 2 == 0 {
            for speck in preview.dust(now) {
                dust(host, uuid, preview.colour(), speck);
            }
        }
    }
    groups.insert("ejector", outlines);
}

fn network(host: &dyn Host, player: &NativeServerPlayer, stack: &ItemStack, groups: &mut Groups) {
    let Some(freq) = logistics::stack_freq(stack) else { return };
    let mut outlines = Vec::new();
    for pos in logistics::places(host, freq) {
        let away: f64 = (0..3).map(|i| (util::centre(pos)[i] - player.position[i]).powi(2)).sum();
        if away > 64.0 * 64.0 {
            continue;
        }
        // `tickPanel`: a Factory Gauge has its panels of this network outlined, not the block.
        let boxes = if host.block(pos) == factory_gauge::ID { factory_gauge::boxes_on(host, pos, freq) } else { outliner::boxes_at(host, pos) };
        for (i, (low, high)) in boxes.into_iter().enumerate() {
            let (low, high) = (low.map(|n| n + rules::STAND_OFF), high.map(|n| n - rules::STAND_OFF));
            let id = slot_of(pos).wrapping_add(i as u64);
            outlines.push(Outline::around(id, low, high, NETWORK[0], 1.0 / 32.0).blinking(NETWORK[1]));
        }
    }
    groups.insert("network", outlines);
}

// --- the package ports ------------------------------------------------------------------------------------

/// `Vec3.atBottomCenterOf`.
fn bottom(pos: Pos) -> [f64; 3] {
    [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5]
}

/// `new AABB(target, target)` with thick lines: a small cube.
fn point(at: [f64; 3], colour: u32) -> Outline {
    Outline::around(0, at, at, colour, 1.0 / 5.0).chasing()
}

/// `PackagePortTargetSelectionHandler.animateConnection`.
fn stream(host: &mut dyn Host, uuid: u128, from: [f64; 3], to: [f64; 3], colour: u32) {
    let now = util::game_time(&*host);
    if now % 2 != 0 {
        return;
    }
    // Four specks over ten ticks of travel.
    let moved = now as f64 / 3.0 % 2.5;
    for i in 0..4 {
        let along = (moved + f64::from(i) * 2.5) / 10.0;
        dust(host, uuid, colour, [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * along));
    }
}

/// A Postbox in the hand with its station picked.
fn postbox(host: &mut dyn Host, player: &NativeServerPlayer, target: [f64; 3], groups: &mut Groups) {
    let Some(look) = looked_at(&*host, player) else {
        groups.insert("port", vec![point(target, VALID)]);
        return;
    };
    let free = |host: &dyn Host, at: Pos| super::diodes_signal::replaceable(&host.block(at));
    let at = if free(&*host, look.pos) { look.pos } else { util::add(look.pos, look.face.normal()) };
    let colour = match train_mail::cannot_reach(target, at) {
        None => {
            hint(host, player.uuid, "create.package_port.valid", "Can be linked from here", VALID);
            VALID
        }
        Some(()) => {
            hint(host, player.uuid, "create.package_port.too_far", "Too far away", INVALID);
            INVALID
        }
    };
    let mut outlines = vec![point(target, colour)];
    if free(&*host, at) {
        let low = at.map(f64::from);
        let (low, high) = ([low[0] + 0.125, low[1], low[2] + 0.125], [low[0] + 0.875, low[1], low[2] + 0.875]);
        outlines.push(Outline::around(1, low, high, colour, 1.0 / 16.0).chasing());
        stream(host, player.uuid, bottom(at), target, colour);
    }
    groups.insert("port", outlines);
}

// --- the chassis' range -----------------------------------------------------------------------------------

/// `ChassisRangeDisplay.DISPLAY_TIME`, and what is left of it once the Wrench is put away.
const RANGE_TICKS: i32 = 200;
const RANGE_TICKS_AWAY: i32 = 20;

struct Range {
    dimension: String,
    chassis: Pos,
    /// `GroupEntry`: the whole group's.
    group: bool,
    /// `currentlySelectedRange`: the one picked on the open board.
    picked: Option<i32>,
    ticks: i32,
}

/// The players holding Ctrl with a Wrench in hand.
static CTRL: Mutex<std::collections::BTreeSet<u128>> = Mutex::new(std::collections::BTreeSet::new());

fn ctrl() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<u128>> {
    CTRL.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn set_ctrl(player: u128, down: bool) {
    if down {
        ctrl().insert(player);
    } else {
        ctrl().remove(&player);
    }
}

/// The chassis whose range each player sees.
static RANGES: Mutex<BTreeMap<u128, Range>> = Mutex::new(BTreeMap::new());

fn ranges() -> std::sync::MutexGuard<'static, BTreeMap<u128, Range>> {
    RANGES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `ChassisScrollValueBehaviour.newSettingHovered`: `range` is picked on the board of the chassis at `pos`, or none is (0).
pub(super) fn pick_range(host: &dyn Host, player: u128, pos: Pos, range: i32, group: bool) {
    let picked = (range > 0).then(|| range.min(MAX_CHASSIS_RANGE));
    let dimension = host.dimension().to_owned();
    ranges().insert(player, Range { dimension, chassis: pos, group, picked, ticks: RANGE_TICKS });
}

/// `ChassisRangeDisplay.tick`: the blocks a chassis takes along. Looked up again twice a second (Create only when it is
/// looked at anew).
fn chassis_range(host: &mut dyn Host, uuid: u128, wrench: bool) {
    let found = {
        let mut ranges = ranges();
        let Some(range) = ranges.get_mut(&uuid) else { return };
        range.ticks -= 1;
        if !wrench {
            range.ticks = range.ticks.min(RANGE_TICKS_AWAY);
        }
        (range.ticks > 0 && range.dimension == host.dimension()).then_some((range.chassis, range.group, range.picked, range.ticks))
    };
    let Some((pos, group, picked, ticks)) = found else {
        ranges().remove(&uuid);
        show(host, uuid, "chassis", Vec::new());
        return;
    };
    if ticks % 10 != 9 {
        return;
    }
    let blocks = if group {
        let all: Vec<Pos> = chassis_block::group(&*host, pos).into_iter().filter_map(|at| taken_along(&*host, at, picked)).flatten().collect();
        let all: std::collections::BTreeSet<Pos> = all.into_iter().collect();
        Some(all.into_iter().collect())
    } else {
        taken_along(&*host, pos, picked)
    };
    let Some(blocks) = blocks else {
        ranges().remove(&uuid);
        show(host, uuid, "chassis", Vec::new());
        return;
    };
    let cluster = Outline::cluster(slot_of(pos), blocks, 0xFF_FFFF, 1.0 / 16.0).textured(Some(Texture::HighlightCheckered));
    show(host, uuid, "chassis", vec![cluster]);
}

/// `ChassisBlockEntity.getIncludedBlockPositions(null, true)`; None where there is no chassis any more.
fn taken_along(host: &dyn Host, pos: Pos, picked: Option<i32>) -> Option<Vec<Pos>> {
    let range = chassis_block::range_at(host, pos).map(|own| picked.unwrap_or(own))?;
    let level = host.level(host.dimension())?;
    let state = State::parse(&state_text(host, level, pos)?);
    let world = HostWorld::new(host)?;
    Some(chassis_targets(&world, &state, pos, range, None))
}

