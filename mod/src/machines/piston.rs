//! The Mechanical Piston and the Sticky Mechanical Piston (`MechanicalPistonBlock`,
//! `MechanicalPistonBlockEntity`, `LinearActuatorBlockEntity`, `PistonContraption`,
//! `MechanicalPistonRenderer`) on the contraption engine (`contraption.rs`, where the design and
//! the differences common to every contraption are written; the rules are
//! `create_kinetics::rules::piston`).
//!
//! A piston with Piston Extension Poles behind it takes the poles, a head and the blocks in a line
//! in front of it (and what sticks to those: slime, honey, attached blocks) when it starts
//! turning or an empty hand clicks it, and moves them along its facing by RPM / 512 blocks a
//! tick up to the length of its poles (`getExtensionRange`), until something is in the way or the
//! rotation stops. A Sticky Piston pulls the block in front of its head back as well.
//!
//! Known differences from Create:
//! - A piston that is stopped is set down once the rotation has been absent for half a second
//!   (`QUIET_TICKS`, so that a reload or a network being solved again doesn't drop it), not at
//!   once.
//! - The structure collects as `PistonContraption` does, but nothing rides it or is pushed by it
//!   (see `contraption.rs`).
//! - Breaking a pole or the head doesn't break the rest of the piston (`playerWillDestroy`);
//!   breaking the piston while it runs sets the structure down first.
//! - The assembly exception is shown on the action bar of the players near and in the goggle
//!   overlay (`goggles.rs`, `IDisplayAssemblyExceptions`), with or without goggles.
//! - The piston's own shape while extended or moving is Create's (`AllShapes.MECHANICAL_PISTON*`).

use create_kinetics::rules::sequence_context::{self as sequence, Limit};
use create_kinetics::rules::sequenced_gearshift::Op;
use create_kinetics::rules::contraption::{self as rules, State, Transform, add, relative};
use create_kinetics::rules::piston as piston_rules;
use create_kinetics::{Dir, Kind, Node, Pos, looking};
use super::advancements;
use crate::compat::{
    BlockEntityEvent, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound, DestroyBlockEvent, Flow,
    Hooks, Host, LevelHost, ModBlockEntity, RightClickBlockEvent, StateForPlacementEvent, Tag,
    UseItemOnEvent,
};

use super::contraption::{
    self as engine, ASSEMBLE, CONTRAPTION, HostWorld, LAST_EXCEPTION, RUNNING, SYNC_TIME,
};
use super::actor;
use super::actor_draw;
use super::portable_interface_motion as psi_motion;
use create_kinetics::rules::actor::{Carrier, Structure, speed_reversed};
use crate::{kinetic, util};

const NORMAL: &str = "create:mechanical_piston";
const STICKY: &str = "create:sticky_mechanical_piston";

// Saved as `LinearActuatorBlockEntity.write` and `MechanicalPistonBlockEntity.write` name them.
const OFFSET: &str = "Offset";
const EXTENSION_LENGTH: &str = "ExtensionLength";
/// `PistonContraption.initialExtensionProgress`, which Create saves in the contraption (`InitialLength`).
const INITIAL_LENGTH: &str = "InitialLength";

struct Piston;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Piston)
}

fn is_piston(id: &str) -> bool {
    id == NORMAL || id == STICKY
}

fn flag(value: bool) -> Tag {
    Tag::Byte(i8::from(value))
}

/// The block entity's state as the tick reads it.
struct Saved {
    running: bool,
    offset: f32,
    time: i64,
    /// `sequencedOffsetLimit`, from the snapshot on.
    limit: Option<Limit>,
    range: i32,
    assemble: bool,
}

fn saved(entity: &ModBlockEntity) -> Saved {
    Saved {
        running: util::boolean(&entity.nbt, RUNNING),
        offset: util::float(&entity.nbt, OFFSET).unwrap_or(0.0),
        time: util::long(&entity.nbt, SYNC_TIME),
        limit: kinetic::limit_of(&entity.nbt, kinetic::OFFSET_LIMIT),
        range: util::int(&entity.nbt, EXTENSION_LENGTH),
        assemble: util::boolean(&entity.nbt, ASSEMBLE),
    }
}

/// Where the structure is at `now`, moving `velocity` a tick from its snapshot until a sequenced move is done.
fn offset_at(state: &Saved, velocity: f32, now: f64) -> f32 {
    let now = sequence::reached(state.limit, state.time, velocity, now);
    piston_rules::offset_at(state.offset, state.time, velocity, now, state.range)
}

/// Writes `value` under `key` when it differs: a write counts as a change whatever it holds.
fn put(entity: &mut ModBlockEntity, key: &str, value: Tag) {
    if util::differs(&entity.nbt, key, &value) {
        entity.nbt.insert(key.into(), value);
    }
}

fn state_of(host: &dyn Host, pos: Pos) -> Option<(Dir, bool)> {
    let facing = util::facing(host, pos, "facing")?;
    let along_first = host.block_property(pos, "axis_along_first").as_deref() == Some("true");
    Some((facing, along_first))
}

/// Where the structure is at game time `t` and a tick before (`solid`): the piston's offset follows
/// its snapshot and speed, as the drawing and the tick do.
pub(crate) fn solid_sample(
    host: &dyn Host,
    pos: Pos,
    entity: &ModBlockEntity,
    anchor: Pos,
    t: f64,
) -> Option<crate::solid::Sample> {
    if !is_piston(&entity.id) {
        return None;
    }
    let state = saved(entity);
    if !state.running {
        return None;
    }
    let (facing, _) = state_of(host, pos)?;
    let speed = piston_rules::velocity(psi_motion::moving_rpm(entity, kinetic::speed(entity)), facing);
    let at = |t: f64| {
        piston_rules::position(anchor, facing, offset_at(&state, speed, t))
    };
    Some(crate::solid::Sample::Slide { now: at(t), prev: at(t - 1.0) })
}

/// The state of the piston at `pos` as the rules want it.
fn block_state(host: &dyn Host, pos: Pos) -> Option<State> {
    let level = host.level(host.dimension())?;
    crate::compat::state_text(host, level, pos).map(|text| State::parse(&text))
}

/// `LinearActuatorBlockEntity.assemble` as `MechanicalPistonBlockEntity.assemble` does it.
/// Returns whether the piston is running now.
fn assemble(
    host: &mut dyn Host,
    pos: Pos,
    entity: &mut ModBlockEntity,
    facing: Dir,
    rpm: f32,
    now: i64,
    manual: bool,
) -> bool {
    let dimension = host.dimension().to_owned();
    let Some(piston) = block_state(host, pos) else {
        return false;
    };
    let velocity = piston_rules::velocity(rpm, facing);
    let retract = velocity < 0.0;
    engine::prepare(host);
    let checked = {
        let Some(world) = HostWorld::new(&*host) else {
            return false;
        };
        piston_rules::assemble(&world, pos, facing, retract, &piston).map(|(collected, found)| {
            // Whether the first step is already blocked: `isCollidingWithWorld`. The structure's
            // blocks are keyed by position relative to the anchor, shifted back by the
            // extension the piston already has (`PistonContraption.toLocalPos`).
            let local = |p: Pos| relative(rules::sub(p, collected.anchor), facing, -collected.initial);
            let mut states = std::collections::BTreeMap::new();
            for (p, state) in collected.poles.iter().chain(found.blocks.iter()) {
                states.insert(local(*p), state.clone());
            }
            let movement = piston_rules::movement_direction(rpm, facing.axis());
            let anchor = relative(collected.anchor, facing, collected.initial);
            let first = relative(anchor, movement, 1);
            let blocked = rules::colliders(&states, movement, &engine::solid)
                .iter()
                .any(|c| rules::blocked_by(&world, add(first, *c), states.get(c)));
            (collected, found, blocked)
        })
    };
    let (collected, found, first_blocked) = match checked {
        Ok(done) => done,
        Err(fail) => {
            let changed = engine::store_exception(entity, Some(&fail));
            if manual {
                engine::tell_near(host, pos, &fail);
            }
            if changed {
                host.block_entity_sync(pos);
            }
            return false;
        }
    };
    if first_blocked {
        return false;
    }
    // Check if not at the limit already.
    let resulting = collected.initial as f32 + velocity.signum() * 0.5;
    if resulting <= 0.0 || resulting >= collected.extension_length as f32 {
        return false;
    }
    let moving = engine::capture(host, collected.anchor, &found.blocks, &collected.poles, &|p| {
        // `PistonContraption.toLocalPos`: global, minus the anchor, shifted back by the
        // extension the piston already has.
        relative(
            [p[0] - collected.anchor[0], p[1] - collected.anchor[1], p[2] - collected.anchor[2]],
            facing,
            -collected.initial,
        )
    });
    advancements::assembled(host, pos, &moving);
    // `removeBlocksFromWorld(level, startPos)`: the blocks are at `local + anchor + k * facing`.
    let origin = relative(collected.anchor, facing, collected.initial);
    engine::remove_from_world(host, &moving, &|local| add(local, origin), &mut |host, at, _| {
        // `customBlockRemoval`: the piston's own cell keeps the piston, in its moving state.
        if at == pos {
            host.set_block_property(pos, "state", "moving");
            return true;
        }
        false
    });
    engine::set_live(&dimension, pos, moving.clone());
    entity
        .nbt
        .insert(CONTRAPTION.into(), Tag::Compound(moving.to_nbt(false)));
    entity.nbt.insert(RUNNING.into(), flag(true));
    entity
        .nbt
        .insert(EXTENSION_LENGTH.into(), Tag::Int(collected.extension_length));
    util::set_float(&mut entity.nbt, OFFSET, collected.initial as f32);
    entity.nbt.insert(INITIAL_LENGTH.into(), Tag::Int(collected.initial));
    entity.nbt.insert(SYNC_TIME.into(), Tag::Long(now));
    engine::store_exception(entity, None);
    host.block_entity_sync(pos);
    // `AllSoundEvents.CONTRAPTION_ASSEMBLE.playOnServer(level, worldPosition)`.
    util::create_sound_at(host, "contraption_assemble", pos, 1.0, 1.0);
    true
}

/// Sets the structure of the piston at `pos` down with its anchor `offset` blocks out along the
/// facing, as `ControlledContraptionEntity.disassemble` does. Returns the offset it settled at.
fn set_down(host: &mut dyn Host, pos: Pos, nbt: &Compound, facing: Dir, offset: f32, range: i32) -> Option<i32> {
    let dimension = host.dimension().to_owned();
    // `Contraption.stop`: the actors on the structure stop first.
    actor::stop(host, pos, nbt);
    // The entity's `disassemble` and the piston's own both play `CONTRAPTION_DISASSEMBLE`.
    util::create_sound_at(host, "contraption_disassemble", pos, 1.0, 1.0);
    util::create_sound_at(host, "contraption_disassemble", pos, 1.0, 1.0);
    let live = engine::live(&dimension, pos, nbt)?;
    let moving = &live.moving;
    let settled = piston_rules::grid_offset(offset, range);
    // `MechanicalPistonBlockEntity.disassemble`: the piston reads as extended first.
    host.set_block_property(pos, "state", "extended");
    let transform = Transform::translation(relative(moving.anchor, facing, settled));
    engine::place_in_world(host, moving, &transform, &mut |host, at, state| {
        // `customBlockPlacement`: what lands on the piston's cell is never placed; a head there
        // means the piston is back in.
        if at == pos {
            if !state.is(engine::POLE) {
                host.set_block_property(pos, "state", "retracted");
            }
            return true;
        }
        false
    });
    engine::forget_live(&dimension, pos);
    Some(settled)
}

/// Breaks what goes with the block at `pos` of a piston (`rules::piston::broken_with`).
fn break_arm(host: &mut dyn Host, pos: Pos) {
    let Some(broken) = HostWorld::new(host).map(|world| piston_rules::broken_with(&world, pos)) else { return };
    let drops = host.acting_player().is_none_or(|player| player.game_mode != util::CREATIVE);
    for at in broken.gone {
        // Collected drops are left out in creative.
        host.destroy_block(at, None, !drops);
    }
    if let Some(base) = broken.base {
        host.set_block_property(base, "state", "retracted");
        host.change_mod_block_entity(base, &mut |entity| util::set_float(&mut entity.nbt, OFFSET, 0.0));
        host.block_entity_sync(base);
    }
}

fn stop(entity: &mut ModBlockEntity, settled: i32, now: i64) {
    entity.nbt.insert(RUNNING.into(), flag(false));
    psi_motion::clear(&mut entity.nbt);
    entity.nbt.remove(&psi_motion::WAITING.into());
    entity.nbt.remove(&CONTRAPTION.into());
    util::set_float(&mut entity.nbt, OFFSET, settled as f32);
    entity.nbt.insert(SYNC_TIME.into(), Tag::Long(now));
    put(entity, ASSEMBLE, flag(false));
}

/// `LinearActuatorBlockEntity.tryDisassemble` at `offset`: the structure is set down, or waits there for the speed to
/// change, as the movement mode says.
fn try_set_down(host: &mut dyn Host, pos: Pos, entity: &mut ModBlockEntity, facing: Dir, offset: f32, range: i32, now: i64) {
    let mode = piston_rules::MovementMode::from_value(util::int(&entity.nbt, super::value_box::SCROLL_VALUE));
    if !mode.sets_down(offset, util::int(&entity.nbt, INITIAL_LENGTH)) {
        let state = saved(entity);
        let velocity = piston_rules::velocity(psi_motion::moving_rpm(entity, kinetic::speed(entity)), facing);
        kinetic::set_limit(
            &mut entity.nbt,
            kinetic::OFFSET_LIMIT,
            sequence::rest(state.limit, state.time, velocity, now),
        );
        util::set_float(&mut entity.nbt, OFFSET, offset);
        entity.nbt.insert(SYNC_TIME.into(), Tag::Long(now));
        entity.nbt.insert(psi_motion::WAITING.into(), flag(true));
        put(entity, ASSEMBLE, flag(false));
        host.block_entity_sync(pos);
        return;
    }
    if let Some(settled) = set_down(host, pos, &entity.nbt.clone(), facing, offset, range) {
        stop(entity, settled, now);
        host.block_entity_sync(pos);
    }
}

fn new_entity() -> Compound {
    let mut nbt = kinetic::new_entity();
    nbt.insert(RUNNING.into(), flag(false));
    nbt.insert(ASSEMBLE.into(), flag(false));
    nbt.insert(EXTENSION_LENGTH.into(), Tag::Int(0));
    nbt.insert(SYNC_TIME.into(), Tag::Long(0));
    nbt.insert(LAST_EXCEPTION.into(), Tag::String("".into()));
    util::set_float(&mut nbt, OFFSET, 0.0);
    nbt
}

impl Hooks for Piston {
    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        is_piston(event.block).then(|| (event.block.to_owned(), new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if is_piston(event.block) {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if !is_piston(&event.entity.id) {
            return;
        }
        let pos = event.pos;
        let Some((facing, along_first)) = state_of(host, pos) else {
            return;
        };
        let node = Node {
            impact: piston_rules::IMPACT,
            ..Node::passive(Kind::shafts(&piston_rules::shaft_faces(facing, along_first)))
        };
        let previous = kinetic::speed(event.entity);
        let Some((rpm, changed)) = kinetic::tick(host, pos, event.entity, node) else {
            return; // The network jammed and the block broke.
        };
        let now = util::game_time(host);
        let dimension = host.dimension().to_owned();
        let entity = &mut *event.entity;
        let mut state = saved(entity);
        let quiet = engine::quiet_ticks(&dimension, pos, rpm);
        let (limit, armed) = kinetic::follow(&*host, pos, Op::TurnDistance, state.limit, rpm);
        let changed = changed || armed;
        let manual = util::int(&entity.nbt, ASSEMBLE) == i32::from(engine::ASKED);

        // `onSpeedChanged`: the structure follows the old speed up to now, then the new one.
        if changed {
            if state.running {
                // `LinearActuatorBlockEntity.onSpeedChanged`: a piston that turns round (or stops)
                // stops its actors (`Contraption.stop`).
                if speed_reversed(previous, rpm) {
                    actor::restart(host, pos, &entity.nbt);
                }
                let velocity = piston_rules::velocity(psi_motion::moving_rpm(entity, previous), facing);
                let offset = offset_at(&state, velocity, now as f64);
                util::set_float(&mut entity.nbt, OFFSET, offset);
                entity.nbt.insert(SYNC_TIME.into(), Tag::Long(now));
                state.limit = sequence::rest(state.limit, state.time, velocity, now);
                state.offset = offset;
                state.time = now;
                put(entity, psi_motion::WAITING, flag(false));
            }
            if armed {
                state.limit = limit;
            }
            kinetic::set_limit(&mut entity.nbt, kinetic::OFFSET_LIMIT, state.limit);
            if !state.assemble {
                entity.nbt.insert(ASSEMBLE.into(), flag(true));
            }
            state.assemble = true;
            host.block_entity_sync(pos);
        }

        // `assembleNextTick`, which a waiting structure doesn't look at.
        let waiting = psi_motion::is_waiting(&entity.nbt);
        if state.assemble && !waiting {
            if state.running {
                if rpm != 0.0 {
                    put(entity, ASSEMBLE, flag(false));
                    state.assemble = false;
                } else if quiet >= engine::QUIET_TICKS {
                    // The rotation is gone: set the structure down where it is, if the mode wants that.
                    let velocity = piston_rules::velocity(psi_motion::moving_rpm(entity, previous), facing);
                    let offset = offset_at(&state, velocity, now as f64);
                    try_set_down(host, pos, entity, facing, offset, state.range, now);
                    return;
                }
            } else {
                put(entity, ASSEMBLE, flag(false));
                state.assemble = false;
                if rpm != 0.0 {
                    if assemble(host, pos, entity, facing, rpm, now, manual) {
                        state = saved(entity);
                    }
                }
            }
        }

        if !state.running {
            return;
        }
        let Some(live) = engine::live(&dimension, pos, &entity.nbt) else {
            // A structure that can't be read: nothing to move.
            return;
        };
        // One that has just lost its rotation waits for that to last.
        if rpm == 0.0 && state.assemble && !waiting {
            return;
        }
        // Where the structure is this tick, and whether it has reached an end or something in
        // its way (`LinearActuatorBlockEntity.tick`: the structure is moved by this tick's step
        // first, then looked at).
        // `PortableStorageInterfaceMovement`: an interface on the structure holds it still beside a
        // stationary one (the snapshot is moved to now, then the structure follows no speed).
        {
            let held = psi_motion::is_stalled(&entity.nbt);
            let speed = piston_rules::velocity(psi_motion::moving_rpm(entity, rpm), facing);
            let anchor = live.moving.anchor;
            let origin = |t: f64| {
                let offset = offset_at(&state, speed, t);
                piston_rules::position(anchor, facing, offset)
            };
            let pose = psi_motion::Pose::Translating { origin: &origin };
            // The actors on the structure (drills, saws...) may stall it too (`tickActors`).
            let acted = actor::tick(host, pos, entity, &pose, now, Carrier::Controlled, Structure::Other);
            let want = psi_motion::tick(host, pos, &live.moving, &pose, now) | acted;
            if want != held {
                let offset = offset_at(&state, speed, now as f64);
                state.limit = sequence::rest(state.limit, state.time, speed, now);
                kinetic::set_limit(&mut entity.nbt, kinetic::OFFSET_LIMIT, state.limit);
                util::set_float(&mut entity.nbt, OFFSET, offset);
                entity.nbt.insert(SYNC_TIME.into(), Tag::Long(now));
                psi_motion::set_stalled(&*host, pos, entity, want, now);
                state.offset = offset;
                state.time = now;
                host.block_entity_sync(pos);
            }
        }
        let mut velocity = piston_rules::velocity(psi_motion::moving_rpm(entity, rpm), facing);
        let offset = offset_at(&state, velocity, now as f64);
        let next = offset_at(&state, velocity, (now + 1) as f64);
        // As far as its instruction goes: it runs into nothing, and is set down if that is at an end.
        let arrived = sequence::arrived(state.limit, state.time, velocity, now);
        if arrived {
            velocity = 0.0;
        }
        // At rest it is at an end only when its mode was changed there.
        let rests = (arrived || rpm == 0.0) && !waiting && !psi_motion::is_stalled(&entity.nbt);
        let at_end = ((velocity > 0.0 || rests) && next >= state.range as f32)
            || ((velocity < 0.0 || rests) && next <= 0.0);
        let mut settle_at = None;
        if velocity != 0.0 {
            let movement = if velocity > 0.0 { facing } else { facing.opposite() };
            let position = piston_rules::position(live.moving.anchor, facing, next);
            let cell = piston_rules::collision_anchor(position, movement);
            if live.blocked(&*host, movement, cell) {
                // `collided`: back to the grid cell the structure left.
                settle_at = Some(piston_rules::grid_offset(offset, state.range) as f32);
            }
        }
        if settle_at.is_none() && at_end {
            settle_at = Some(next);
        }
        if let Some(offset) = settle_at {
            try_set_down(host, pos, entity, facing, offset, state.range, now);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let entity = event.entity;
        if !is_piston(&entity.id) {
            return None;
        }
        let state = saved(entity);
        let mut tag = kinetic::update_tag(entity);
        tag.insert(RUNNING.into(), flag(state.running));
        util::set_float(&mut tag, OFFSET, state.offset);
        tag.insert(SYNC_TIME.into(), Tag::Long(state.time));
        kinetic::copy_limit(&entity.nbt, &mut tag, kinetic::OFFSET_LIMIT);
        tag.insert(EXTENSION_LENGTH.into(), Tag::Int(state.range));
        // Present even when empty: a client keeps what a missing key had.
        let line = match util::get(&entity.nbt, LAST_EXCEPTION) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        tag.insert(LAST_EXCEPTION.into(), Tag::String(line.as_str().into()));
        tag.insert(CONTRAPTION.into(), engine::client_contraption(entity));
        psi_motion::add_to_tag(&mut tag, &entity.nbt);
        tag.insert(psi_motion::WAITING.into(), flag(psi_motion::is_waiting(&entity.nbt)));
        Some(tag)
    }

    /// `MechanicalPistonRenderer`: the shaft through the casing, and the structure.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if !is_piston(event.block) {
            return;
        }
        let Some(facing) = host
            .block_state_property(event.state, "facing")
            .and_then(Dir::from_name)
        else {
            return;
        };
        let along_first = host.block_state_property(event.state, "axis_along_first") == Some("true");
        let rpm = kinetic::speed(event.entity);
        let draw = &mut *event.draw;
        kinetic::draw_shaft(host, draw, piston_rules::rotation_axis(facing, along_first), rpm, event.pos);
        let state = saved(event.entity);
        let parsed = engine::parsed(event.pos, event.entity);
        let Some(parsed) = parsed else {
            draw.keep();
            return;
        };
        let now = draw.game_time as f64 + f64::from(draw.partial);
        let offset =
            offset_at(&state, piston_rules::velocity(psi_motion::moving_rpm(event.entity, rpm), facing), now);
        // The anchor is the cell in front of the piston; the structure's blocks are at
        // `local + anchor + offset * facing`.
        let n = facing.normal();
        let anchor = parsed.moving.anchor;
        let base = [0, 1, 2].map(|i| (anchor[i] - event.pos[i]) as f32 + n[i] as f32 * offset);
        // How it moves, for the actors' heads.
        let speed = piston_rules::velocity(psi_motion::moving_rpm(event.entity, rpm), facing);
        psi_motion::set_reach(&event.entity.nbt, draw);
        actor_draw::set_motion(if psi_motion::is_stalled(&event.entity.nbt) {
            actor_draw::Motion::Stalled
        } else {
            let arrived = sequence::arrived(state.limit, state.time, speed, draw.game_time);
            actor_draw::Motion::Slide(if arrived { 0.0 } else { speed.abs() })
        });
        engine::draw_blocks_at(host, draw, &parsed, base, Some(event.pos));
    }

    /// Where the structure draws: from the piston along the facing for the whole extension.
    fn block_entity_render_bounding_box(
        &self,
        host: &dyn Host,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        if !is_piston(event.block) {
            return;
        }
        let Some(parsed) = engine::parsed(event.pos, event.entity) else {
            return;
        };
        let Some(facing) = host
            .block_state_property(event.state, "facing")
            .and_then(Dir::from_name)
        else {
            return;
        };
        let range = util::int(&event.entity.nbt, EXTENSION_LENGTH).max(0);
        let (e, n) = (parsed.extent, facing.normal());
        for i in 0..3 {
            let rel = parsed.moving.anchor[i] - event.pos[i];
            let travel = n[i] * range;
            let (lo, hi) = (rel + e[i] + travel.min(0), rel + e[i + 3] + 1 + travel.max(0));
            event.bounds[i] = event.bounds[i].min(lo as f32 - 1.0);
            event.bounds[i + 3] = event.bounds[i + 3].max(hi as f32 + 1.0);
        }
    }

    /// `DirectionalAxisKineticBlock.getStateForPlacement` without the shaft beside it.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if !is_piston(&context.item) {
            return None;
        }
        let look = looking(context.yaw, context.pitch);
        let horizontal = create_kinetics::rules::saw::horizontal_direction(context.yaw);
        let (facing, along_first) = piston_rules::placement(look, horizontal, context.sneaking);
        let state = level.state_with_property(event.state, "facing", facing.name())?;
        level
            .state_with_property(
                state,
                "axis_along_first",
                if along_first { "true" } else { "false" },
            )
            .map(Some)
    }

    /// The Wrench turns a retracted piston (`MechanicalPistonBlock.onWrenched`); a slime ball
    /// on the head's face makes it sticky (`useItemOn`).
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let block = host.block(event.pos);
        if !is_piston(&block) {
            return Flow::Continue;
        }
        let pos = event.pos;
        if &*event.stack.item == util::WRENCH {
            let clicked = Dir::from_normal(event.face);
            return util::wrench(host, pos, |host| {
                if host.block_property(pos, "state").as_deref() != Some("retracted") {
                    return;
                }
                let (Some((facing, along_first)), Some(clicked)) = (state_of(host, pos), clicked) else {
                    return;
                };
                let (next_facing, next_along) = piston_rules::wrench(facing, along_first, clicked);
                if next_facing != facing {
                    host.set_block_property(pos, "facing", next_facing.name());
                }
                if next_along != along_first {
                    host.set_block_property(pos, "axis_along_first", if next_along { "true" } else { "false" });
                }
            });
        }
        if &*event.stack.item != "minecraft:slime_ball" || block != NORMAL {
            return Flow::Continue;
        }
        let Some((facing, along_first)) = state_of(host, pos) else {
            return Flow::Continue;
        };
        if host.block_property(pos, "state").as_deref() != Some("retracted")
            || Dir::from_normal(event.face) != Some(facing)
        {
            return Flow::Continue;
        }
        if let Some(player) = host.acting_player() {
            if player.sneaking || player.game_mode == util::SPECTATOR {
                return Flow::Continue;
            }
            if player.game_mode != util::CREATIVE {
                host.take_items("minecraft:slime_ball", 1);
            }
        }
        let sticky = State::new(STICKY)
            .with("facing", facing.name())
            .with("axis_along_first", if along_first { "true" } else { "false" })
            .with("state", "retracted");
        engine::place_state(host, pos, &sticky);
        // `MechanicalPistonBlock.useItemOn`: `SLIME_ADDED.playOnServer(level, pos, .5f, 1)`.
        util::create_sound_at(host, "slime_added", pos, 0.5, 1.0);
        Flow::Cancel
    }

    /// `MechanicalPistonBlock.useItemOn`: an empty hand starts the assembly.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        if !is_piston(&host.block(pos)) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.sneaking || player.game_mode == util::SPECTATOR || player.game_mode == 2 {
            return Flow::Continue;
        }
        if host.held_stack(player.uuid).is_some_and(|stack| stack.count > 0) {
            return Flow::Continue;
        }
        if !util::first_click(host, player.uuid, pos) {
            return Flow::Cancel;
        }
        host.change_mod_block_entity(pos, &mut |entity| {
            entity.nbt.insert(ASSEMBLE.into(), Tag::Byte(engine::ASKED));
        });
        Flow::Cancel
    }

    /// `playerWillDestroy`: a piston's arm goes with the piston, its head or one of its poles. `LinearActuatorBlockEntity.remove`:
    /// a piston broken while it runs sets its structure down first.
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        let pos = event.pos;
        let block = host.block(pos);
        let piston = is_piston(&block);
        if (piston || block == engine::HEAD || block == engine::POLE) && !util::picking_up() {
            break_arm(host, pos);
        }
        if !piston {
            return Flow::Continue;
        }
        let Some(entity) = host.mod_block_entity(pos) else {
            return Flow::Continue;
        };
        let state = saved(&entity);
        if !state.running {
            return Flow::Continue;
        }
        let Some((facing, _)) = state_of(host, pos) else {
            return Flow::Continue;
        };
        let rpm = kinetic::speed(&entity);
        let now = util::game_time(host);
        let velocity = piston_rules::velocity(psi_motion::moving_rpm(&entity, rpm), facing);
        let offset = offset_at(&state, velocity, now as f64);
        set_down(host, pos, &entity.nbt, facing, offset, state.range);
        Flow::Continue
    }
}
