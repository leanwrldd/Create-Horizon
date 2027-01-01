//! Drawing a train's carriages (`CarriageContraptionEntityRenderer`, `ContraptionEntityRenderer`,
//! `OrientedContraptionEntity.applyLocalTransforms`, `StandardBogeyRenderer`).
//!
//! # Why a block entity in an invisible block
//!
//! Horizon gives a mod no entity it can draw (a general entity type, `declare_general_entity`, has a record, a payload
//! and a tick, and no renderer), so a carriage is drawn the way every moving structure of this port is: by a block
//! entity's draw hook. A train runs anywhere on the graph, so the block entity can't stay where it was put: each
//! carriage has an *anchor*, a `create:carriage_anchor` block (no shape, no item, an empty model) that `trains.rs`
//! keeps in an air cell within a few blocks of the carriage and moves when the carriage gets too far from it. The
//! anchor's block entity holds the carriage's structure (Create's `Contraption` layout, as the pistons keep theirs)
//! and its pose; the draw hook turns and moves what it draws by the pose each frame (`translate` and `rotate_about`,
//! no `keep()`, as a moving piston is drawn), so the anchor block itself only changes every few blocks of travel.
//!
//! The server sends the pose as news (`Motion`: the position, the velocity, the yaw and pitch and how they are
//! changing, at a game time) every tick while the carriage moves and once when it stops; the client runs the
//! pose on from the news (`Motion::at`, at most six ticks) so the carriage moves smoothly between updates. The update
//! tag is the block entity's whole data, structure included (a mod's hook can't tell a chunk being sent from a block
//! change, and `set_client_update_fields`' one-shot fields only ride on top of that tag), so the anchor's data is
//! rewritten and sent only when the carriage stops, when its bogeys change and every 40 ticks while it moves. The
//! news in between goes alone as a message (`POSE_CHANNEL`, `PoseNews`: about 100 bytes) to the players within 96
//! blocks, from each player's own tick (`server_players` can be empty in single player); the client draws from
//! whichever is newer, the message or the block entity's data.
//!
//! The wheels turn with the distance moved (`CarriageBogey.updateAngles`): the server sends each bogey's angle, how it
//! turns each tick, and the bogey's own yaw and pitch; the bogeys are drawn from their wheel angles with the pieces of
//! `StandardBogeyRenderer` (two shafts, the frame and the wheels; the large one with its drive, belt, piston and pin).
//! The bogey blocks themselves are in the structure and are drawn with it, as Create does.
//!
//! Differences from Create: the bogeys' belt texture isn't scrolled (a `shiftUVScrolling`),
//! the coupling between two carriages is drawn while both are, no smoke, and a carriage further
//! than a block entity is drawn (about 64 blocks) from the viewer isn't drawn.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::burner_head as aim_rules;
use create_kinetics::rules::trains::carriage_pose::{self as pose, BogeyNews, BogeyPart, CENTRE, Motion, Op, CarriagePose, PoseNews};
use create_kinetics::rules::contraption::State;
use create_kinetics::rules::ponder_bogey;
use create_kinetics::rules::trains::bogey;
use create_kinetics::Pos;
use crate::compat::{
    BlockEntityDraw, BlockEntityEvent, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, Compound, Hooks, Host, ModBlockEntity, NetFromServerEvent,
    PlayerTickEvent, StandaloneModelsEvent, Tag,
};

use super::contraption as engine;
use super::trains;
use crate::solid::Sample;
use crate::solid::registry::Side;
use crate::util;

pub const ANCHOR: &str = "create:carriage_anchor";
/// How far (blocks) a carriage may get from its anchor block before the anchor is moved.
pub const ANCHOR_RADIUS: f64 = 6.0;

// The anchor's saved data: Create's `Contraption` layout for the structure, the rest is ours.
pub const TRAIN: &str = "TrainId";
pub const CARRIAGE: &str = "CarriageId";
/// The carriage's place in its train (`carriageIndex`), for the sounds.
pub const INDEX: &str = "Index";
/// The blocks to the next carriage (`Train.carriageSpacing`), none for the last.
pub const NEXT: &str = "NextSpacing";
pub const POSITION: &str = "Pos";
pub const VELOCITY: &str = "Vel";
pub const YAW: &str = "Yaw";
pub const YAW_RATE: &str = "YawRate";
pub const PITCH: &str = "Pitch";
pub const PITCH_RATE: &str = "PitchRate";
pub const TIME: &str = "Time";
pub const INITIAL_YAW: &str = "InitialYaw";
pub const BOGEYS: &str = "Bogeys";
pub const DERAILED: &str = "Derailed";
/// The local positions of the burners that wear the Train Hat (`BlazeBurnerMovementBehaviour.shouldRenderHat`).
pub const HATS: &str = "Hats";

struct Draw;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Draw)
}

// --- the saved form -------------------------------------------------------------------------------------------------

fn doubles(v: [f64; 3]) -> Tag {
    Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect())
}

fn doubles_of(nbt: &Compound, key: &str) -> Option<[f64; 3]> {
    match util::get(nbt, key) {
        Some(Tag::List(list)) if list.len() == 3 => {
            let at = |i: usize| match &list[i] {
                Tag::Double(bits) => Some(f64::from_bits(*bits)),
                _ => None,
            };
            Some([at(0)?, at(1)?, at(2)?])
        }
        _ => None,
    }
}

/// What the anchor's data says of a bogey.
#[derive(Clone, Debug, PartialEq)]
pub struct BogeyData {
    pub large: bool,
    pub upside_down: bool,
    pub leading: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub wheel: f64,
    pub wheel_rate: f64,
}

/// The pose news and the bogeys, written by `trains.rs` into the anchor's data.
pub fn write_pose(nbt: &mut Compound, motion: &Motion, initial_yaw: f32, spacing: i32, index: i32, bogeys: &[BogeyData], derailed: bool) {
    nbt.insert(INDEX.into(), Tag::Int(index));
    nbt.insert(POSITION.into(), doubles(motion.position));
    nbt.insert(VELOCITY.into(), doubles(motion.velocity));
    util::set_float(nbt, YAW, motion.yaw);
    util::set_float(nbt, YAW_RATE, motion.yaw_rate);
    util::set_float(nbt, PITCH, motion.pitch);
    util::set_float(nbt, PITCH_RATE, motion.pitch_rate);
    nbt.insert(TIME.into(), Tag::Long(motion.time));
    util::set_float(nbt, INITIAL_YAW, initial_yaw);
    nbt.insert("Spacing".into(), Tag::Int(spacing));
    nbt.insert(DERAILED.into(), Tag::Byte(i8::from(derailed)));
    let list = bogeys
        .iter()
        .map(|b| {
            let mut c = Compound::new();
            c.insert("Large".into(), Tag::Byte(i8::from(b.large)));
            c.insert("UpsideDown".into(), Tag::Byte(i8::from(b.upside_down)));
            c.insert("Leading".into(), Tag::Byte(i8::from(b.leading)));
            util::set_float(&mut c, "Yaw", b.yaw);
            util::set_float(&mut c, "Pitch", b.pitch);
            c.insert("Wheel".into(), Tag::Double(b.wheel.to_bits()));
            c.insert("WheelRate".into(), Tag::Double(b.wheel_rate.to_bits()));
            Tag::Compound(c)
        })
        .collect();
    nbt.insert(BOGEYS.into(), Tag::List(list));
}

/// Saved while an actor holds the train still (`Contraption.stalled` on the client).
pub const HELD: &str = "Held";

/// Saves how far the next carriage is, 0 for the last one.
pub fn write_next(nbt: &mut Compound, next: Option<i32>) {
    nbt.insert(NEXT.into(), Tag::Int(next.unwrap_or(0)));
}

/// Saves which burners wear the hat; the pose's own write leaves it alone.
pub fn write_hats(nbt: &mut Compound, hats: &[Pos]) {
    let list = hats.iter().map(|p| Tag::IntArray(p.to_vec())).collect();
    nbt.insert(HATS.into(), Tag::List(list));
}

fn hats_of(nbt: &Compound) -> Vec<Pos> {
    match util::get(nbt, HATS) {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn motion_of(nbt: &Compound) -> Option<Motion> {
    Some(Motion {
        position: doubles_of(nbt, POSITION)?,
        velocity: doubles_of(nbt, VELOCITY)?,
        yaw: util::float(nbt, YAW).unwrap_or(0.0),
        yaw_rate: util::float(nbt, YAW_RATE).unwrap_or(0.0),
        pitch: util::float(nbt, PITCH).unwrap_or(0.0),
        pitch_rate: util::float(nbt, PITCH_RATE).unwrap_or(0.0),
        time: util::long(nbt, TIME),
    })
}

fn bogeys_of(nbt: &Compound) -> Vec<BogeyData> {
    let Some(Tag::List(list)) = util::get(nbt, BOGEYS) else { return Vec::new() };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let double = |key: &str| match util::get(c, key) {
                Some(Tag::Double(bits)) => f64::from_bits(*bits),
                _ => 0.0,
            };
            Some(BogeyData {
                large: util::boolean(c, "Large"),
                upside_down: util::boolean(c, "UpsideDown"),
                leading: util::boolean(c, "Leading"),
                yaw: util::float(c, "Yaw").unwrap_or(0.0),
                pitch: util::float(c, "Pitch").unwrap_or(0.0),
                wheel: double("Wheel"),
                wheel_rate: double("WheelRate"),
            })
        })
        .collect()
}

// --- drawing ---------------------------------------------------------------------------------------------------------

fn f32s(v: [f64; 3]) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

/// Applies Java's `PoseStack` calls in order: the first is the outermost.
pub(super) fn apply(draw: &mut BlockEntityDraw, ops: &[Op], pivot: [f32; 3]) {
    for op in ops {
        match *op {
            Op::Translate(by) => draw.translate(f32s(by)),
            Op::RotateY(a) => draw.rotate_about([0.0, 1.0, 0.0], a, pivot),
            Op::RotateX(a) => draw.rotate_about([1.0, 0.0, 0.0], a, pivot),
            Op::RotateZ(a) => draw.rotate_about([0.0, 0.0, 1.0], a, pivot),
        }
    }
}

fn draw_structure(
    host: &dyn Host,
    draw: &mut BlockEntityDraw,
    parsed: &engine::Parsed,
    carriage: Option<Pos>,
    hats: &[Pos],
    aim: Option<&super::burner::Aim>,
    motion: super::actor_draw::Motion,
) {
    let light = draw.light();
    for (index, block) in parsed.moving.blocks.iter().enumerate() {
        draw.push();
        draw.translate([block.local[0] as f32, block.local[1] as f32, block.local[2] as f32]);
        parsed.light(host, draw, index);
        super::sliding_door::on_structure(carriage, block.local);
        super::portable_interface_motion::at_block(block.local);
        // `ControlsBlock.updateShape`: the block is `open` in a contraption.
        if block.state.is(create_kinetics::rules::trains::carriage_contraption::CONTROLS) {
            let mut open: State = block.state.clone();
            open.set("open", "true");
            engine::draw_carried(host, draw, parsed, index, &open);
            let facing = block.state.get("facing").and_then(create_kinetics::Dir::from_name).unwrap_or(create_kinetics::Dir::North);
            super::train_controls::draw_levers(host, draw, carriage, block.local, facing);
        } else {
            engine::draw_carried(host, draw, parsed, index, &block.state);
        }
        // The burner's head, in a hat when it conducts a train that has a schedule (`Hats`, written by `trains.rs`).
        let goggles = block.data.as_ref().is_some_and(|data| util::get(data, "Goggles").is_some());
        super::burner::draw_in_structure(host, draw, &block.state, block.local, hats.contains(&block.local), goggles, aim);
        super::actor_draw::draw_actor(host, draw, &block.state, block.local, motion);
        draw.pop();
    }
    draw.set_light(light);
    super::portable_interface_motion::end_reach();
    super::sliding_door::off_structure();
}

/// `StandardBogeyRenderer`: the parts under the bogey's own pose.
fn draw_bogey_parts(host: &dyn Host, draw: &mut BlockEntityDraw, large: bool, wheel_angle: f32) {
    draw.push();
    draw.translate([0.0, pose::STYLE_DROP as f32, 0.0]);
    for part in pose::standard_bogey(large, wheel_angle) {
        draw.push();
        match part {
            BogeyPart::Shaft { axis, at, angle, .. } => {
                draw.translate(f32s(at));
                // `center().rotateZDegrees(angle).uncenter()` (or X for the secondary shaft).
                let about = if axis == 'x' { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
                draw.rotate_about(about, angle, CENTRE.map(|v| v as f32));
                let axis_name = if axis == 'x' { "x" } else { "z" };
                host.draw_block(draw, "create:shaft", &[("axis", axis_name)]);
            }
            BogeyPart::Model { model, at, angle_x, then, unturn, scale, .. } => {
                draw.translate(f32s(at));
                draw.rotate_about([1.0, 0.0, 0.0], angle_x, [0.0; 3]);
                draw.translate(f32s(then));
                if unturn != 0.0 {
                    draw.rotate_about([1.0, 0.0, 0.0], unturn, [0.0; 3]);
                }
                if scale != 1.0 {
                    draw.scale([scale, scale, scale]);
                }
                host.draw_model(draw, model, 0xFF_FFFF);
            }
        }
        draw.pop();
    }
    draw.pop();
}

/// A carriage as it was last drawn, for the coupling to its neighbour.
struct Drawn {
    /// The time it was drawn for, to tell two carriages of one frame from an old one.
    now: f64,
    /// Where couplings hold on to it: its front and its back.
    anchors: [[f64; 3]; 2],
    /// The blocks to the next carriage (`Train.carriageSpacing`).
    next: Option<i32>,
}

/// The carriages drawn, by train and place in it.
static DRAWN: LazyLock<Mutex<HashMap<(create_kinetics::rules::trains::graph::Uuid, i32), Drawn>>> = LazyLock::new(Mutex::default);

/// `CarriageCouplingRenderer`: whichever of two neighbours is drawn second in a frame draws the coupling between them.
fn draw_couplings(host: &dyn Host, draw: &mut BlockEntityDraw, block: Pos, nbt: &Compound, now: f64, at: &CarriagePose, bogeys: &[BogeyData]) {
    let Some(train) = util::get(nbt, TRAIN).and_then(trains::tag_uuid) else { return };
    let index = util::int(nbt, INDEX);
    let spacing = util::int(nbt, "Spacing");
    let (Some(lead), Some(trail)) = (bogeys.iter().find(|b| b.leading), bogeys.last()) else { return };
    let offset = bogey::CONNECTOR_ANCHOR_OFFSET;
    let anchor = |b: &BogeyData, front: bool| {
        pose::coupling_anchor(at, b.upside_down, lead.upside_down, b.leading, spacing, b.yaw, b.pitch, front, offset)
    };
    let own = Drawn { now, anchors: [anchor(lead, true), anchor(trail, false)], next: Some(util::int(nbt, NEXT)).filter(|n| *n > 0) };
    let mut out = Vec::new();
    {
        let mut drawn = lock(&DRAWN);
        if drawn.len() > 256 {
            drawn.retain(|_, d| (now - d.now).abs() < 20.0);
        }
        let this_frame = |i: i32| drawn.get(&(train, i)).filter(|d| d.now == now);
        let pairs = [this_frame(index - 1).map(|before| (before, &own)), this_frame(index + 1).map(|after| (&own, after))];
        for (first, second) in pairs.into_iter().flatten() {
            if let Some(blocks) = first.next {
                out.push(pose::coupling([first.anchors[1], second.anchors[0]], blocks, [offset[2]; 2]));
            }
        }
        drawn.insert((train, index), own);
    }
    for c in out {
        for (end, turns) in c.ends.iter().zip(&c.heads) {
            draw.push();
            draw.translate([0, 1, 2].map(|i| (end[i] - f64::from(block[i])) as f32));
            apply(draw, turns, [0.0; 3]);
            super::structure_light::light(host, draw, [0.0; 3], 0);
            host.draw_model(draw, pose::COUPLING_HEAD, 0xFF_FFFF);
            draw.pop();
        }
        draw.push();
        draw.translate([0, 1, 2].map(|i| (c.ends[0][i] - f64::from(block[i])) as f32));
        apply(draw, &c.cable, [0.0; 3]);
        draw.scale([1.0, 1.0, c.stretch]);
        for _ in 0..c.pieces {
            super::structure_light::light(host, draw, [0.0; 3], 0);
            host.draw_model(draw, pose::COUPLING_CABLE, 0xFF_FFFF);
            draw.translate([0.0, 0.0, 0.25]);
        }
        draw.pop();
    }
}

/// A bogey block (`BogeyBlockEntityRenderer`): the frame and wheels under the block's centre, turned when the block lies along
/// X. In a Ponder scene the wheels are at the angle `animateBogey` has brought them to (`rules::ponder_bogey`); a bogey placed in
/// the world, waiting to be assembled, stands still. Once assembled its carriage draws it.
fn submit_ponder_bogey(host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(size) = ponder_bogey::size_of(event.block) else { return };
    let distance = crate::float(&event.entity.nbt, crate::ponder::ANIMATED).unwrap_or(0.0);
    let along_x = host.block_state_property(event.state, "axis").as_deref() == Some("x");
    let draw = &mut *event.draw;
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    if along_x {
        draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.0; 3]);
    }
    draw_bogey_parts(host, draw, size.id == bogey::LARGE.id, ponder_bogey::wheel_angle(distance, size));
    draw.pop();
}

// --- the pose news between data updates ------------------------------------------------------------------------------

/// The channel the pose news goes on.
pub const POSE_CHANNEL: &str = "create:carriage_pose";
/// How far (blocks) from an anchor a player is sent its news: a block entity is drawn within 64 blocks.
const NEWS_RANGE: f64 = 96.0;
/// News older than this (ticks) is dropped.
const NEWS_LIFE: i64 = 200;

impl From<&BogeyData> for BogeyNews {
    fn from(b: &BogeyData) -> Self {
        BogeyNews {
            large: b.large,
            upside_down: b.upside_down,
            leading: b.leading,
            yaw: b.yaw,
            pitch: b.pitch,
            wheel: b.wheel,
            wheel_rate: b.wheel_rate,
        }
    }
}

impl From<&BogeyNews> for BogeyData {
    fn from(b: &BogeyNews) -> Self {
        BogeyData {
            large: b.large,
            upside_down: b.upside_down,
            leading: b.leading,
            yaw: b.yaw,
            pitch: b.pitch,
            wheel: b.wheel,
            wheel_rate: b.wheel_rate,
        }
    }
}

/// The server's latest news of each carriage: its dimension, a number that grows with each news, the encoded news.
struct Published {
    dimension: String,
    seq: u64,
    motion: Motion,
    bytes: Vec<u8>,
}

static PUBLISHED: LazyLock<Mutex<HashMap<Pos, Published>>> = LazyLock::new(Mutex::default);
/// What each player has been sent: carriage to news number.
static SENT: LazyLock<Mutex<HashMap<u128, HashMap<Pos, u64>>>> = LazyLock::new(Mutex::default);
static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// The client's latest news of each carriage.
static RECEIVED: LazyLock<Mutex<HashMap<Pos, PoseNews>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &'static LazyLock<Mutex<T>>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The key of the carriage an anchor's data is of: the same whichever block it is drawn by.
pub fn carriage_key(nbt: &Compound) -> Option<Pos> {
    let train = util::get(nbt, TRAIN).and_then(trains::tag_uuid)?;
    Some(trains::seat_key(train, util::int(nbt, CARRIAGE)))
}

/// The server: a carriage's new pose, for the players near it (sent from their own ticks).
pub fn publish(dimension: &str, carriage: Pos, motion: &Motion, bogeys: &[BogeyData], derailed: bool) {
    let news = PoseNews { carriage, motion: *motion, derailed, bogeys: bogeys.iter().map(BogeyNews::from).collect() };
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let entry = Published { dimension: dimension.to_owned(), seq, motion: *motion, bytes: news.encode() };
    lock(&PUBLISHED).insert(carriage, entry);
}

/// The server: a carriage is gone.
pub fn forget(carriage: Pos) {
    lock(&PUBLISHED).remove(&carriage);
}

/// The server, in a player's tick: the news near them they haven't had.
fn send_news(host: &mut dyn Host) {
    let Some(player) = host.acting_player() else { return };
    let dimension = host.dimension();
    let now = util::game_time(&*host);
    let mut out = Vec::new();
    {
        let mut published = lock(&PUBLISHED);
        published.retain(|_, p| now - p.motion.time <= NEWS_LIFE);
        if published.is_empty() {
            return;
        }
        let mut sent = lock(&SENT);
        let seen = sent.entry(player.uuid).or_default();
        seen.retain(|carriage, _| published.contains_key(carriage));
        for (carriage, p) in published.iter() {
            if p.dimension != dimension || seen.get(carriage).is_some_and(|s| *s >= p.seq) {
                continue;
            }
            let d = [0, 1, 2].map(|i| p.motion.position[i] - player.position[i]);
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > NEWS_RANGE * NEWS_RANGE {
                continue;
            }
            seen.insert(*carriage, p.seq);
            out.push(p.bytes.clone());
        }
    }
    for bytes in out {
        let _ = host.net_send_to_player(player.uuid, POSE_CHANNEL, &bytes);
    }
}

/// The client: the motion and bogeys to draw an anchor from, the news if it is newer than the block entity's data.
pub(super) fn latest(nbt: &Compound) -> Option<(Motion, Vec<BogeyData>)> {
    let saved = motion_of(nbt);
    let received = lock(&RECEIVED);
    match (saved, carriage_key(nbt).and_then(|key| received.get(&key))) {
        (Some(saved), Some(news)) if news.motion.time > saved.time => {
            Some((news.motion, news.bogeys.iter().map(BogeyData::from).collect()))
        }
        (None, Some(news)) => Some((news.motion, news.bogeys.iter().map(BogeyData::from).collect())),
        (Some(saved), _) => Some((saved, bogeys_of(nbt))),
        (None, None) => None,
    }
}

fn submit(host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = &event.entity.nbt;
    let Some(parsed) = engine::parsed(event.pos, event.entity) else { return };
    let Some((motion, bogeys)) = latest(nbt) else { return };
    let draw = &mut *event.draw;
    // Between its last tick and this one, as an entity is drawn (`Mth.lerp(partialTicks, xOld, getX())`) and so as the
    // player standing on it is.
    let now = draw.game_time as f64 + f64::from(draw.partial) - 1.0;
    let at: CarriagePose = motion.at(now);
    let dt = (now - motion.time as f64).clamp(-1.0, pose::LOOKAHEAD);
    let origin = [0, 1, 2].map(|i| at.position[i] - f64::from(event.pos[i]));
    let initial_yaw = util::float(nbt, INITIAL_YAW).unwrap_or(0.0);
    let spacing = util::int(nbt, "Spacing");

    draw.push();
    draw.translate(f32s(origin));
    // The structure, turned about its first block's middle (`applyLocalTransforms`).
    draw.push();
    let ops = pose::carriage_ops(at.yaw, at.pitch, initial_yaw);
    apply(draw, &ops, CENTRE.map(|v| v as f32));
    // Where the camera and the carriage's motion are in the structure's own frame, for the burners' heads
    // (`BlazeBurnerMovementBehaviour.getTargetAngle`: `reverseRotation` of both).
    let aim = host.client_state().and_then(|client| client.eye_position).map(|eye| {
        let from_block = [0, 1, 2].map(|i| eye[i] - f64::from(event.pos[i]) - origin[i]);
        super::burner::Aim {
            camera: Some(aim_rules::to_local(from_block, &ops, CENTRE)),
            motion: Some(aim_rules::vector_to_local(motion.velocity, &ops)),
            initial_along_x: (initial_yaw.rem_euclid(180.0) - 90.0).abs() < 1.0,
            owner: event.pos,
        }
    });
    let carriage = carriage_key(nbt);
    if let Some(carriage) = carriage {
        super::train_controls::drawn(carriage, at.yaw);
    }
    let speed = motion.velocity.iter().map(|v| v * v).sum::<f64>().sqrt() as f32;
    let actors = if util::boolean(nbt, HELD) {
        super::actor_draw::Motion::Stalled
    } else {
        super::actor_draw::Motion::Slide(speed)
    };
    super::portable_interface_motion::set_reach(nbt, draw);
    draw_structure(host, draw, &parsed, carriage, &hats_of(nbt), aim.as_ref(), actors);
    draw.pop();
    // The bogeys (`translateBogey`) from the entity's position.
    let leading_upside_down = bogeys.iter().find(|b| b.leading).is_some_and(|b| b.upside_down);
    for b in &bogeys {
        draw.push();
        let ops = pose::bogey_ops(
            b.upside_down,
            leading_upside_down,
            b.leading,
            spacing,
            pose::view_y_rot(at.yaw),
            at.pitch,
            b.yaw,
            b.pitch,
        );
        apply(draw, &ops, [0.0; 3]);
        // `getBogeyLightCoords`: where the bogey is.
        super::structure_light::light(host, draw, [0.0, 0.5, 0.0], 0);
        let wheel = ((b.wheel + b.wheel_rate * dt) % 360.0) as f32;
        draw_bogey_parts(host, draw, b.large, wheel);
        draw.pop();
    }
    draw.pop();
    draw_couplings(host, draw, event.pos, nbt, now, &at, &bogeys);
}

/// The client: a carriage's news, kept while nothing newer is.
pub(crate) fn receive(news: PoseNews) {
    let mut received = lock(&RECEIVED);
    if received.len() > 1024 {
        let newest = news.motion.time;
        received.retain(|_, old| newest - old.motion.time <= NEWS_LIFE);
    }
    if received.get(&news.carriage).is_none_or(|old| old.motion.time < news.motion.time) {
        received.insert(news.carriage, news);
    }
}

impl Hooks for Draw {
    /// The server: a player's tick sends them the carriage news near them.
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        send_news(host);
        crate::solid::server::send_set_downs(host);
    }

    /// The client: a carriage's pose news, kept for its anchor's draw.
    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != POSE_CHANNEL {
            return;
        }
        let Some(news) = PoseNews::decode(event.data) else { return };
        receive(news);
    }

    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for model in [pose::FRAME, pose::SMALL_WHEELS, pose::PIN, pose::PISTON, pose::DRIVE, pose::LARGE_WHEELS, pose::BELT, pose::COUPLING_HEAD, pose::COUPLING_CABLE] {
            event.models.push(model.to_owned());
        }
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        // A placed bogey draws its frame and wheels from a block entity, as Create's `AbstractBogeyBlockEntity` does.
        (event.block == ANCHOR || ponder_bogey::size_of(event.block).is_some())
            .then(|| (event.block.to_owned(), Compound::new()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ANCHOR {
            event.ticks = true;
        }
    }

    /// An anchor whose carriage the server doesn't know (a train lost to a world that didn't keep it) goes.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ANCHOR {
            return;
        }
        trains::anchor_tick(host, event);
    }

    /// The whole data: the structure (the form a client reads, with the shapes the server knows) and the pose.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        if event.entity.id != ANCHOR {
            return None;
        }
        let mut tag = event.entity.nbt.clone();
        tag.insert(engine::CONTRAPTION.into(), engine::client_contraption(event.entity));
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != ANCHOR {
            submit_ponder_bogey(host, event);
            return;
        }
        submit(host, event);
    }

    /// The anchor may be [`ANCHOR_RADIUS`] blocks from the carriage and the carriage reaches its extent further.
    fn block_entity_render_bounding_box(&self, _: &dyn Host, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if ponder_bogey::size_of(event.block).is_some() {
            // The large bogey's wheels reach past the block on every side.
            for i in 0..3 {
                event.bounds[i] = event.bounds[i].min(-2.0);
                event.bounds[i + 3] = event.bounds[i + 3].max(3.0);
            }
            return;
        }
        if event.block != ANCHOR {
            return;
        }
        let reach = engine::parsed(event.pos, event.entity)
            .map_or(8, |p| p.extent.iter().map(|e| e.abs()).max().unwrap_or(0) + 4) as f32
            + ANCHOR_RADIUS as f32
            + 2.0;
        for i in 0..3 {
            event.bounds[i] = event.bounds[i].min(-reach);
            event.bounds[i + 3] = event.bounds[i + 3].max(1.0 + reach);
        }
    }
}

/// Where the carriage is at game time `t` and a tick before, for the solid module (`OrientedContraptionEntity`): from
/// the pose news, as it is drawn. The anchor's own data has the pose of up to 40 ticks ago.
pub fn solid_sample(entity: &ModBlockEntity, t: f64, side: Side) -> Option<Sample> {
    if entity.id != ANCHOR {
        return None;
    }
    let motion = match side {
        Side::Client => latest(&entity.nbt)?.0,
        Side::Server => {
            let news = carriage_key(&entity.nbt).and_then(|key| lock(&PUBLISHED).get(&key).map(|p| p.motion));
            newest(motion_of(&entity.nbt), news)?
        }
    };
    Some(sample_at(&motion, util::float(&entity.nbt, INITIAL_YAW).unwrap_or(0.0), t))
}

fn newest(saved: Option<Motion>, news: Option<Motion>) -> Option<Motion> {
    match (saved, news) {
        (Some(saved), Some(news)) if news.time <= saved.time => Some(saved),
        (saved, news) => news.or(saved),
    }
}

/// The client: where a carriage without a block to tell of it is at `t`, for the few ticks its anchor block takes to
/// move. `None` when the news is too old to say.
pub fn sample_without_anchor(carriage: Pos, initial_yaw: f32, t: f64) -> Option<Sample> {
    let motion = lock(&RECEIVED).get(&carriage)?.motion;
    (t - motion.time as f64 <= pose::LOOKAHEAD).then(|| sample_at(&motion, initial_yaw, t))
}

fn sample_at(motion: &Motion, initial_yaw: f32, t: f64) -> Sample {
    let (now, prev) = (motion.at(t), motion.at(t - 1.0));
    Sample::Oriented {
        now: now.position,
        prev: prev.position,
        initial_yaw,
        yaw: now.yaw,
        prev_yaw: prev.yaw,
        pitch: now.pitch,
        prev_pitch: prev.pitch,
    }
}

/// The cell a block of `pos` is in, as a `Pos`.
pub fn cell(position: [f64; 3]) -> Pos {
    [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32]
}
