//! The Clockwork Bearing (`ClockworkBearingBlock`, `ClockworkBearingBlockEntity`,
//! `ClockworkContraption`, `BearingRenderer`) on the contraption engine (`contraption.rs`): two
//! structures, the hour hand from the block in front of it and the minute hand from the first cell
//! in line beyond the hour hand's line, turned about the bearing's axis so they show the day time.
//! The rules are `create_kinetics::rules::clockwork`.
//!
//! The angles follow the day time at most as fast as the bearing turns (`getHourArmSpeed`), so
//! they are worked out tick by tick from a snapshot the controller saves (`HourAngle`,
//! `MinuteAngle` at game time `SyncTime`, with the day time's offset to the game time) and re-saves
//! every five seconds and when the speed changes; the server and every client run the same
//! `Clock::angles_at` and agree without a packet a tick. The second structure is the controller's
//! `Minute` compound, known everywhere by a key of its own (`clockwork::minute_key`,
//! `contraption::saved_as`): it is solid, clicked, sat on and worked by its actors as any structure.
//!
//! Each hand is held still on its own (`isStalled`) by its actors and interfaces.
//!
//! Known differences from Create:
//! - The day time on a client is the game time plus the offset the last snapshot carried, or stands still: after
//!   `/time set` or the daylight cycle going off, the dial follows a second late.
//! - A dimension is natural when it is the Overworld (`dimensionType().natural()`); the Nether and the
//!   End run their dial 24 times faster.
//! - A structure whose controller is broken or wrenched sets both hands down unturned
//!   (`hourAngle = 0; minuteAngle = 0; applyRotations()`).

use create_kinetics::rules::actor::{Carrier, Structure};
use create_kinetics::rules::advancements::CLOCKWORK_BEARING;
use create_kinetics::rules::bearing as bearing_rules;
use create_kinetics::rules::clockwork::{self as rules, Clock, Hands, minute_key};
use create_kinetics::rules::contraption::{Transform, add};
use create_kinetics::rules::drill as drill_rules;
use create_kinetics::{Dir, Kind, Node, Pos};
use super::actor_draw;
use super::advancements;
use super::portable_interface_motion as psi_motion;
use super::actor;
use crate::compat::{
    BlockEntityDraw, BlockEntityEvent, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound, DestroyBlockEvent, Flow, Hooks,
    Host, LevelHost, ModBlockEntity, RightClickBlockEvent, StandaloneModelsEvent, StateForPlacementEvent, Tag,
    UseItemOnEvent,
};

use super::contraption::{
    self as engine, ASSEMBLE, CONTRAPTION, HostWorld, LAST_EXCEPTION, MINUTE, RUNNING, SYNC_TIME,
};
use crate::line_up::Placing;
use create_kinetics::rules::line_up;
use crate::{kinetic, util};

const ID: &str = rules::ID;
/// `AllPartialModels.BEARING_TOP`.
const TOP: &str = "create:block/bearing/top";
const CENTRE: [f32; 3] = [0.5; 3];

// Saved as `ClockworkBearingBlockEntity.write` names them, and what this port keeps besides.
const HOUR_ANGLE: &str = "HourAngle";
const MINUTE_ANGLE: &str = "MinuteAngle";
const OFFSET: &str = "Offset";
const MODE: &str = "ScrollValue";
const DAY_OFFSET: &str = "DayOffset";
const DAY_FROZEN: &str = "DayFrozen";
const NATURAL: &str = "Natural";
const DISASSEMBLE: &str = "Disassemble";
/// How often the snapshot is renewed while the hands run, in ticks.
const RESYNC: i64 = 100;

struct Clockwork;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Clockwork)
}

fn flag(value: bool) -> Tag {
    Tag::Byte(i8::from(value))
}

fn put(entity: &mut ModBlockEntity, key: &str, value: Tag) {
    if util::differs(&entity.nbt, key, &value) {
        entity.nbt.insert(key.into(), value);
    }
}

/// What the two hands of the bearing at `pos` are known by, the hour hand first.
fn keys(pos: Pos) -> [Pos; 2] {
    [pos, minute_key(pos)]
}

fn clock_of(nbt: &Compound, facing: Dir, rpm: f32) -> Clock {
    Clock {
        rpm,
        hands: Hands::from_value(util::int(nbt, MODE)),
        step: facing.sign(),
        natural: util::boolean(nbt, NATURAL),
        day_offset: util::long(nbt, DAY_OFFSET),
        frozen: util::boolean(nbt, DAY_FROZEN),
        held: keys([0; 3]).map(|key| psi_motion::is_held(nbt, key)),
    }
}

/// Where the hand known by `at` is at game time `t`, for `solid`; where it was a tick before the caller knows better
/// (`Sample::following`).
pub(crate) fn solid_sample(host: &dyn Host, pos: Pos, at: Pos, entity: &ModBlockEntity, t: f64) -> Option<crate::solid::Sample> {
    if entity.id != ID || !util::boolean(&entity.nbt, RUNNING) {
        return None;
    }
    let facing = util::facing(host, pos, "facing")?;
    let clock = clock_of(&entity.nbt, facing, kinetic::speed(entity));
    let (hour, minute) = clock.angles_at(angles_of(&entity.nbt), util::long(&entity.nbt, SYNC_TIME), t as i64);
    let now = if at == pos { hour } else { minute };
    Some(crate::solid::Sample::Turn { axis: facing.axis(), now, prev: now })
}

fn angles_of(nbt: &Compound) -> (f32, f32) {
    (util::float(nbt, HOUR_ANGLE).unwrap_or(0.0), util::float(nbt, MINUTE_ANGLE).unwrap_or(0.0))
}

fn store_snapshot(entity: &mut ModBlockEntity, angles: (f32, f32), now: i64) {
    util::set_float(&mut entity.nbt, HOUR_ANGLE, angles.0);
    util::set_float(&mut entity.nbt, MINUTE_ANGLE, angles.1);
    entity.nbt.insert(SYNC_TIME.into(), Tag::Long(now));
}

fn new_entity() -> Compound {
    let mut nbt = kinetic::new_entity();
    nbt.insert(RUNNING.into(), flag(false));
    nbt.insert(ASSEMBLE.into(), flag(false));
    nbt.insert(DISASSEMBLE.into(), flag(false));
    nbt.insert(SYNC_TIME.into(), Tag::Long(0));
    nbt.insert(MODE.into(), Tag::Int(0));
    nbt.insert(OFFSET.into(), Tag::Int(0));
    nbt.insert(LAST_EXCEPTION.into(), Tag::String("".into()));
    util::set_float(&mut nbt, HOUR_ANGLE, 0.0);
    util::set_float(&mut nbt, MINUTE_ANGLE, 0.0);
    nbt
}

/// `ClockworkBearingBlockEntity.assemble`. Returns whether the clock runs now.
fn assemble(host: &mut dyn Host, pos: Pos, entity: &mut ModBlockEntity, facing: Dir, now: i64, manual: bool) -> bool {
    let dimension = host.dimension().to_owned();
    engine::prepare(host);
    let arms = {
        let Some(world) = HostWorld::new(&*host) else { return false };
        rules::assemble(&world, pos, facing)
    };
    let arms = match arms {
        Ok(arms) => arms,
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
    if arms.hour.found.blocks.is_empty() {
        return false;
    }
    // Both hands are read before either leaves the world.
    let hour_anchor = arms.hour.anchor;
    let mut hour = engine::capture(host, hour_anchor, &arms.hour.found.blocks, &[], &|p| {
        [p[0] - hour_anchor[0], p[1] - hour_anchor[1], p[2] - hour_anchor[2]]
    });
    let mut minute = arms.minute.as_ref().map(|(arm, offset)| {
        let anchor = arm.anchor;
        let moving = engine::capture(host, anchor, &arm.found.blocks, &[], &|p| {
            [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]]
        });
        (moving, *offset)
    });
    advancements::award(host, pos, CLOCKWORK_BEARING);
    for hand in std::iter::once(&hour).chain(minute.as_ref().map(|(moving, _)| moving)) {
        advancements::assembled(host, pos, hand);
    }
    engine::remove_from_world(host, &hour, &|local| add(local, hour_anchor), &mut |_, _, _| false);
    if let Some((moving, _)) = &minute {
        let anchor = moving.anchor;
        engine::remove_from_world(host, moving, &|local| add(local, anchor), &mut |_, _, _| false);
    }
    // What hangs on them once both are out of the way.
    engine::hang(host, &mut hour, &arms.hour.found.bearings);
    if let (Some((moving, _)), Some((arm, _))) = (&mut minute, &arms.minute) {
        engine::hang(host, moving, &arm.found.bearings);
    }
    engine::set_live(&dimension, pos, hour.clone());
    entity.nbt.insert(CONTRAPTION.into(), Tag::Compound(hour.to_nbt(false)));
    if let Some((moving, offset)) = &minute {
        engine::set_live(&dimension, minute_key(pos), moving.clone());
        entity.nbt.insert(MINUTE.into(), Tag::Compound(moving.to_nbt(false)));
        entity.nbt.insert(OFFSET.into(), Tag::Int(*offset));
    } else {
        util::remove(&mut entity.nbt, MINUTE);
        entity.nbt.insert(OFFSET.into(), Tag::Int(0));
    }
    entity.nbt.insert(RUNNING.into(), flag(true));
    entity.nbt.insert(NATURAL.into(), flag(dimension == "minecraft:overworld"));
    entity.nbt.insert(DAY_OFFSET.into(), Tag::Long(host.day_time() - now));
    entity.nbt.insert(DAY_FROZEN.into(), flag(false));
    store_snapshot(entity, (0.0, 0.0), now);
    engine::store_exception(entity, None);
    host.block_entity_sync(pos);
    true
}

/// Sets both hands of the bearing at `pos` down, unturned (`disassemble` zeroes the angles first).
fn set_down(host: &mut dyn Host, pos: Pos, nbt: &Compound) {
    let dimension = host.dimension().to_owned();
    // `Contraption.stop`: the actors on both hands stop first.
    for at in keys(pos) {
        actor::stop(host, at, nbt);
    }
    // `AbstractContraptionEntity.disassemble`, once for each hand.
    util::create_sound_at(host, "contraption_disassemble", pos, 1.0, 1.0);
    util::create_sound_at(host, "contraption_disassemble", pos, 1.0, 1.0);
    for at in keys(pos) {
        if let Some(live) = engine::live(&dimension, at, nbt) {
            let transform = Transform::translation(live.moving.anchor);
            engine::place_in_world(host, &live.moving, &transform, &mut |_, _, _| false);
            crate::solid::server::controller_set_down(host, at, &transform);
        }
        engine::forget_live(&dimension, at);
    }
}

/// `AbstractContraptionEntity.tick` of the two hands: what rides on them, their actors and interfaces, and whether these
/// hold one still.
fn tick_hands(host: &mut dyn Host, pos: Pos, entity: &mut ModBlockEntity, facing: Dir, rpm: f32, now: i64) {
    let dimension = host.dimension();
    let clock = clock_of(&entity.nbt, facing, rpm);
    let here = clock.angles_at(angles_of(&entity.nbt), util::long(&entity.nbt, SYNC_TIME), now);
    let next = clock.onward(here, now + 1);
    let mut held = clock.held;
    for (at, (here, next), held) in
        keys(pos).into_iter().zip([(here.0, next.0), (here.1, next.1)]).zip(&mut held).map(|((at, way), held)| (at, way, held))
    {
        let Some(live) = engine::live(dimension, at, &entity.nbt) else { continue };
        let angle = |t: f64| f64::from(here) + f64::from(next - here) * (t - now as f64);
        let pose = psi_motion::Pose::Turning { anchor: live.moving.anchor, axis: facing.axis(), angle: &angle };
        let acted = actor::tick(host, at, entity, &pose, now, Carrier::Controlled, Structure::Other);
        *held = psi_motion::tick(host, at, &live.moving, &pose, now) | acted;
    }
    if held != clock.held {
        store_snapshot(entity, here, now);
        for (at, held) in keys(pos).into_iter().zip(held) {
            psi_motion::set_stalled(&*host, at, entity, held, now);
        }
        host.block_entity_sync(pos);
    }
}

fn stop(entity: &mut ModBlockEntity, now: i64) {
    entity.nbt.insert(RUNNING.into(), flag(false));
    for at in keys([0; 3]) {
        psi_motion::clear_of(&mut entity.nbt, at);
    }
    entity.nbt.remove(&CONTRAPTION.into());
    entity.nbt.remove(&MINUTE.into());
    store_snapshot(entity, (0.0, 0.0), now);
    put(entity, ASSEMBLE, flag(false));
    put(entity, DISASSEMBLE, flag(false));
}

fn node(facing: Dir) -> Node {
    // `BearingBlock.hasShaftTowards`: the one shaft is out of the back.
    Node { impact: rules::IMPACT, ..Node::passive(Kind::shafts(&[bearing_rules::shaft_face(facing)])) }
}

impl Hooks for Clockwork {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.push(TOP.to_owned());
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        (event.block == ID).then(|| (ID.to_owned(), new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ID {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ID {
            return;
        }
        let pos = event.pos;
        let Some(facing) = util::facing(host, pos, "facing") else { return };
        let previous = kinetic::speed(event.entity);
        let Some((rpm, changed)) = kinetic::tick(host, pos, event.entity, node(facing)) else {
            return; // The network jammed and the block broke.
        };
        let now = util::game_time(&*host);
        let dimension = host.dimension().to_owned();
        let entity = &mut *event.entity;
        let running = util::boolean(&entity.nbt, RUNNING);
        let quiet = engine::quiet_ticks(&dimension, pos, rpm);
        let manual = util::int(&entity.nbt, ASSEMBLE) == i32::from(engine::ASKED);

        // `onSpeedChanged`: the hands moved at the old speed up to now, and follow the new one from here.
        if changed {
            if running {
                let before = clock_of(&entity.nbt, facing, previous).angles_at(
                    angles_of(&entity.nbt),
                    util::long(&entity.nbt, SYNC_TIME),
                    now,
                );
                store_snapshot(entity, before, now);
            }
            if !util::boolean(&entity.nbt, ASSEMBLE) {
                entity.nbt.insert(ASSEMBLE.into(), flag(true));
            }
            host.block_entity_sync(pos);
        }

        // A click on a running bearing, or the Wrench, sets the hands down.
        if running && util::boolean(&entity.nbt, DISASSEMBLE) {
            set_down(host, pos, &entity.nbt.clone());
            stop(entity, now);
            host.block_entity_sync(pos);
            return;
        }

        // `assembleNextTick`.
        if util::boolean(&entity.nbt, ASSEMBLE) {
            if running {
                if rpm != 0.0 {
                    put(entity, ASSEMBLE, flag(false));
                } else if quiet >= engine::QUIET_TICKS {
                    set_down(host, pos, &entity.nbt.clone());
                    stop(entity, now);
                    host.block_entity_sync(pos);
                    return;
                }
            } else {
                put(entity, ASSEMBLE, flag(false));
                if rpm != 0.0 || manual {
                    assemble(host, pos, entity, facing, now, manual);
                }
            }
        }

        if !util::boolean(&entity.nbt, RUNNING) {
            return;
        }
        // The snapshot is renewed now and then, so a client works only a short way forward, and when the day time
        // isn't what the clock goes by.
        let clock = clock_of(&entity.nbt, facing, rpm);
        let since = util::long(&entity.nbt, SYNC_TIME);
        if let Some((frozen, offset)) = clock.day_from(since, now, host.day_time(), now.rem_euclid(RESYNC) == 0) {
            store_snapshot(entity, clock.angles_at(angles_of(&entity.nbt), since, now), now);
            entity.nbt.insert(DAY_OFFSET.into(), Tag::Long(offset));
            entity.nbt.insert(DAY_FROZEN.into(), flag(frozen));
            host.block_entity_sync(pos);
        }
        if rpm != 0.0 || !util::boolean(&entity.nbt, ASSEMBLE) {
            tick_hands(host, pos, entity, facing, rpm, now);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let entity = event.entity;
        if entity.id != ID {
            return None;
        }
        let mut tag = kinetic::update_tag(entity);
        tag.insert(RUNNING.into(), flag(util::boolean(&entity.nbt, RUNNING)));
        let (hour, minute) = angles_of(&entity.nbt);
        util::set_float(&mut tag, HOUR_ANGLE, hour);
        util::set_float(&mut tag, MINUTE_ANGLE, minute);
        tag.insert(SYNC_TIME.into(), Tag::Long(util::long(&entity.nbt, SYNC_TIME)));
        tag.insert(DAY_OFFSET.into(), Tag::Long(util::long(&entity.nbt, DAY_OFFSET)));
        tag.insert(DAY_FROZEN.into(), flag(util::boolean(&entity.nbt, DAY_FROZEN)));
        tag.insert(NATURAL.into(), flag(util::boolean(&entity.nbt, NATURAL)));
        tag.insert(MODE.into(), Tag::Int(util::int(&entity.nbt, MODE)));
        tag.insert(OFFSET.into(), Tag::Int(util::int(&entity.nbt, OFFSET)));
        let line = match util::get(&entity.nbt, LAST_EXCEPTION) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        tag.insert(LAST_EXCEPTION.into(), Tag::String(line.as_str().into()));
        tag.insert(CONTRAPTION.into(), engine::client_contraption(entity));
        tag.insert(MINUTE.into(), engine::client_structure(entity, MINUTE));
        for at in keys(event.pos) {
            psi_motion::add_to_tag_of(&mut tag, &entity.nbt, at);
        }
        Some(tag)
    }

    /// `BearingRenderer`: half a shaft out of the back, the top turning with the hour hand, and the
    /// two hands, each about the axis through its own anchor.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != ID {
            return;
        }
        let Some(facing) = host.block_state_property(event.state, "facing").and_then(Dir::from_name) else {
            return;
        };
        let rpm = kinetic::speed(event.entity);
        let draw = &mut *event.draw;
        kinetic::draw_shaft_half(host, draw, facing.opposite(), rpm, event.pos);

        let running = util::boolean(&event.entity.nbt, RUNNING);
        let clock = clock_of(&event.entity.nbt, facing, rpm);
        let snapshot_time = util::long(&event.entity.nbt, SYNC_TIME);
        let frame = draw.game_time as f64 + f64::from(draw.partial);
        let whole = frame.floor() as i64;
        let here = if running { clock.angles_at(angles_of(&event.entity.nbt), snapshot_time, whole) } else { (0.0, 0.0) };
        // `Mth.lerp(partialTicks, hourAngle, hourAngle + getHourArmSpeed())`.
        let partial = (frame - whole as f64) as f32;
        let ahead = if running { clock.onward(here, whole + 1) } else { here };
        let lerp = |a: f32, b: f32| a + (b - a) * partial;
        let (hour, minute) = (lerp(here.0, ahead.0), lerp(here.1, ahead.1));
        // For the actors and interfaces on a hand.
        let acts = |draw: &BlockEntityDraw, at: Pos, degrees: f32| {
            psi_motion::set_reach_of(&event.entity.nbt, at, draw);
            actor_draw::set_motion(if psi_motion::is_held(&event.entity.nbt, at) {
                actor_draw::Motion::Stalled
            } else {
                actor_draw::Motion::Turn { axis: facing.axis(), radians: degrees.to_radians() }
            });
        };

        let axis = facing.axis().unit();
        draw.push();
        if hour != 0.0 {
            draw.rotate_about(axis, hour, CENTRE);
        }
        draw.push();
        let (up_axis, degrees) = bearing_rules::up_to(facing);
        if degrees != 0.0 {
            draw.rotate_about(up_axis.unit(), degrees, CENTRE);
        }
        host.draw_model(draw, TOP, 0xFF_FFFF);
        draw.pop();
        draw.pop();

        let pos = event.pos;
        if let Some(parsed) = engine::parsed(pos, event.entity) {
            let anchor = parsed.moving.anchor;
            let n = facing.normal();
            let pivot = [0, 1, 2].map(|i| n[i] as f32 + 0.5);
            draw.push();
            draw.rotate_about(axis, hour, pivot);
            let base = [0, 1, 2].map(|i| (anchor[i] - pos[i]) as f32);
            acts(draw, pos, ahead.0 - here.0);
            engine::draw_turned(host, draw, &parsed, base, Some(pos), &[(facing.axis(), -hour)]);
            draw.pop();
        }
        if let Some(parsed) = engine::parsed(minute_key(pos), event.entity) {
            let anchor = parsed.moving.anchor;
            let pivot = [0, 1, 2].map(|i| (anchor[i] - pos[i]) as f32 + 0.5);
            draw.push();
            draw.rotate_about(axis, minute, pivot);
            let base = [0, 1, 2].map(|i| (anchor[i] - pos[i]) as f32);
            acts(draw, minute_key(pos), ahead.1 - here.1);
            engine::draw_turned(host, draw, &parsed, base, Some(minute_key(pos)), &[(facing.axis(), -minute)]);
            draw.pop();
        }
        // The angles change every frame: nothing is kept.
    }

    /// Where the hands turn: cubes about both anchors as wide as their farthest block.
    fn block_entity_render_bounding_box(&self, _: &dyn Host, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if event.block != ID {
            return;
        }
        let pos = event.pos;
        for parsed in keys(pos).into_iter().filter_map(|at| engine::parsed(at, event.entity)) {
            let reach = parsed.reach() + 2;
            for i in 0..3 {
                let rel = parsed.moving.anchor[i] - pos[i];
                event.bounds[i] = event.bounds[i].min((rel - reach) as f32);
                event.bounds[i + 3] = event.bounds[i + 3].max((rel + reach) as f32);
            }
        }
    }

    /// `DirectionalKineticBlock.getStateForPlacement`: its back to the shaft beside it, else facing the player.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        if &*event.context.item != ID {
            return None;
        }
        let it = Placing::of(event);
        let facing = line_up::directional(it.stance, it.shaft());
        level.state_with_property(event.state, "facing", facing.name()).map(Some)
    }

    /// The Wrench turns the bearing and sets its hands down (`ClockworkBearingBlock.onWrenched`).
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != util::WRENCH || host.block(event.pos) != ID {
            return Flow::Continue;
        }
        let (pos, clicked) = (event.pos, Dir::from_normal(event.face));
        util::wrench(host, pos, |host| {
            let (Some(facing), Some(clicked)) = (util::facing(host, pos, "facing"), clicked) else {
                return;
            };
            let mut running = false;
            host.change_mod_block_entity(pos, &mut |entity| {
                running = util::boolean(&entity.nbt, RUNNING);
                if running {
                    put(entity, DISASSEMBLE, flag(true));
                }
            });
            let next = drill_rules::wrench_facing(facing, clicked);
            if !running && next != facing {
                host.set_block_property(pos, "facing", next.name());
            }
        })
    }

    /// `ClockworkBearingBlock.useItemOn`: an empty hand starts or ends the assembly.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        if host.block(pos) != ID {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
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
            if util::boolean(&entity.nbt, RUNNING) {
                put(entity, DISASSEMBLE, flag(true));
            } else {
                entity.nbt.insert(ASSEMBLE.into(), Tag::Byte(engine::ASKED));
            }
        });
        Flow::Cancel
    }

    /// `ClockworkBearingBlockEntity.remove`: a bearing broken while it runs sets its hands down first.
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        let pos = event.pos;
        if host.block(pos) != ID {
            return Flow::Continue;
        }
        let Some(entity) = host.mod_block_entity(pos) else { return Flow::Continue };
        if !util::boolean(&entity.nbt, RUNNING) {
            return Flow::Continue;
        }
        set_down(host, pos, &entity.nbt);
        Flow::Continue
    }
}

