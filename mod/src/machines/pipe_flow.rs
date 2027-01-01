//! The pipes of a level (`rules/pipe_flow.rs`): one net of all pumps, stepped once a tick; the fluid it moves between tanks
//! and open ends (`FluidNetwork.tick`); the stream a Glass Fluid Pipe shows (`TransparentStraightPipeRenderer`); and the
//! drops at an open end (`PipeConnection.spawnParticles`).
//!
//! A glass pipe is told only when a flow in it starts, stops or turns round (`Flow`), and a client works out how far it
//! has come from the time it began. A pump carries which of its ends drip (`Drips`), and each client makes the drops.
//! The net isn't saved: after a reload the pipes fill again, unseen where the glass still shows its flow.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use create_kinetics::Dir;
use create_kinetics::rules::fluids as fluid_rules;
use create_kinetics::rules::open_pipe as open_rules;
use create_kinetics::rules::pipe_flow::{self as rules, Face, Net, Reach, Shown};
use create_kinetics::rules::potion_fluid;
use create_kinetics::rules::pump::{Endpoint, Side, distribute, flow_speed, transfer_speed};

use super::fluids::{self, GLASS_FLUID_PIPE, MECHANICAL_PUMP, direction};
use super::open_pipe;
use crate::compat::{BlockEntitySubmitEvent, BlockEntityTickEvent, Compound, Hooks, Host, Tag};
use crate::util;

type Pos = [i32; 3];

/// A glass pipe's flows.
const FLOW: &str = "Flow";
/// The open ends of a pump's network with a flow at them.
const DRIPS: &str = "Drips";
/// How often a pump looks at its pipes again, and a net at its glass, valves and filters.
const REFRESH: i64 = 20;
/// Long enough ago for any flow to have come all the way.
const LONG_AGO: i64 = 1000;
/// How long pipes may take to fill again after a reload before the glass loses a flow that isn't there.
const SETTLED: i64 = 100;

/// What a turning pump reaches.
struct Pump {
    facing: Dir,
    speed: f32,
    looked: i64,
    seen: i64,
    reaches: Vec<Reach>,
    ends: Vec<Endpoint>,
}

/// The pumps and pipes of a level.
#[derive(Default)]
struct Pipes {
    net: Net,
    pumps: BTreeMap<Pos, Pump>,
    ends: BTreeMap<Face, Endpoint>,
    /// What the open ends hold; each is saved in the pumps that reach it.
    open: open_pipe::Tanks,
    glass: BTreeSet<Pos>,
    /// Valves and filtered pipes, and what each was asked.
    gates: Vec<Pos>,
    passes: HashMap<(Pos, Arc<str>), bool>,
    /// A pump came, went or reaches something else.
    dirty: bool,
    ticked: i64,
    refreshed: i64,
    /// When a flow last changed.
    changed: i64,
}

static PIPES: Mutex<Option<HashMap<String, Pipes>>> = Mutex::new(None);

fn with<R>(dimension: &str, f: impl FnOnce(&mut Pipes) -> R) -> R {
    let mut guard = PIPES.lock().unwrap_or_else(PoisonError::into_inner);
    let levels = guard.get_or_insert_with(HashMap::new);
    if !levels.contains_key(dimension) {
        levels.insert(dimension.to_owned(), Pipes::default());
    }
    f(levels.get_mut(dimension).expect("just put in"))
}

/// Works on a level's pipes with the host at hand: the lock isn't held, as the host may run hooks.
fn apart<R>(host: &mut dyn Host, f: impl FnOnce(&mut dyn Host, &mut Pipes) -> R) -> R {
    let dimension = host.dimension();
    let mut pipes = with(dimension, std::mem::take);
    let result = f(host, &mut pipes);
    with(dimension, |place| *place = pipes);
    result
}

// --- what the pumps say ------------------------------------------------------------------------------------

/// Whether the pump at `pump` has to work out what it reaches.
pub fn wants_look(dimension: &str, pump: Pos, facing: Dir, speed: f32, now: i64) -> bool {
    with(dimension, |pipes| {
        pipes.pumps.get(&pump).is_none_or(|p| p.facing != facing || p.speed != speed || now - p.looked >= REFRESH)
    })
}

/// What the pump at `pump` reaches on its two sides.
pub fn reach(host: &mut dyn Host, pump: Pos, facing: Dir, speed: f32, now: i64, (pull, push): (Side, Side), nbt: &Compound) {
    let reaches: Vec<Reach> = pull.reaches.into_iter().chain(push.reaches).collect();
    let ends: Vec<Endpoint> = pull.endpoints.into_iter().chain(push.endpoints).collect();
    with(host.dimension(), |pipes| {
        let known = pipes.pumps.get(&pump);
        if known.is_none() {
            for (end, tank) in open_pipe::load(nbt) {
                pipes.open.entry(end).or_insert(tank);
            }
        }
        pipes.dirty |= known.is_none_or(|p| p.reaches != reaches || p.ends != ends);
        pipes.pumps.insert(pump, Pump { facing, speed, looked: now, seen: now, reaches, ends });
    });
}

/// The pump at `pump` stopped or broke.
pub fn stop(host: &mut dyn Host, pump: Pos) {
    if !with(host.dimension(), |pipes| pipes.pumps.remove(&pump).is_some()) {
        return;
    }
    let now = util::game_time(host);
    apart(host, |host, pipes| pipes.lay(host, now));
}

/// The fluids that have come all the way into the pipe at `pos` through one of its ends (`FluidTransportBehaviour.getFlow`:
/// `inbound` and `complete`).
pub(crate) fn arrived(dimension: &str, pos: Pos) -> Vec<Arc<str>> {
    with(dimension, |pipes| {
        let flows = Dir::ALL.into_iter().filter_map(|face| pipes.net.flow((pos, face)));
        flows.filter(|flow| flow.inbound && flow.complete()).map(|flow| flow.fluid.clone()).collect()
    })
}

/// A turning pump's tick: the first of a tick moves all fluid of the level.
pub fn run(host: &mut dyn Host, pump: Pos, now: i64, nbt: &mut Compound) {
    let due = with(host.dimension(), |pipes| {
        if let Some(known) = pipes.pumps.get_mut(&pump) {
            known.seen = now;
        }
        std::mem::replace(&mut pipes.ticked, now) != now
    });
    if due {
        apart(host, |host, pipes| pipes.tick(host, now));
    }
    let (held, drips) = with(host.dimension(), |pipes| {
        let ends = pipes.pumps.get(&pump).map_or(&[][..], |p| &p.ends);
        let open = || ends.iter().filter(|e| e.open);
        let held = open()
            .filter_map(|e| Some(((e.handler, e.face), pipes.open.get(&(e.handler, e.face))?.clone())))
            .collect();
        (held, open().filter_map(|e| pipes.drip_at(e)).collect())
    });
    open_pipe::save(nbt, &held);
    drip(host, pump, nbt, drips);
}

// --- the level's tick --------------------------------------------------------------------------------------

impl Pipes {
    /// Lays the net out for what the pumps reach now.
    fn lay(&mut self, host: &mut dyn Host, now: i64) {
        self.dirty = false;
        self.changed = now;
        let lost = self.net.lay(self.pumps.values().flat_map(|p| p.reaches.iter().copied()));
        self.ends = self.pumps.values().flat_map(|p| &p.ends).map(|e| (e.pipe_face(), *e)).collect();
        let ends = &self.ends;
        self.open.retain(|(handler, face), _| {
            ends.values().any(|e| e.open && (e.handler, e.face) == (*handler, *face))
        });
        self.refresh(host, now);
        for pos in lost.into_iter().map(|(pos, _)| pos).collect::<BTreeSet<_>>() {
            self.show(host, now, pos);
        }
    }

    /// Finds the pipes that show their flow or may keep one out: the Wrench and a filter change them under a pump.
    fn refresh(&mut self, host: &mut dyn Host, now: i64) {
        self.refreshed = now;
        self.passes.clear();
        self.glass.clear();
        self.gates.clear();
        for pos in self.net.blocks() {
            if host.block(pos) == GLASS_FLUID_PIPE {
                self.glass.insert(pos);
            } else if fluids::is_gate(&*host, pos) {
                self.gates.push(pos);
            }
        }
        let settled = now - self.changed > SETTLED;
        for pos in &self.glass {
            if settled || Dir::ALL.into_iter().any(|face| self.net.flow((*pos, face)).is_some()) {
                self.show(host, now, *pos);
            }
        }
    }

    fn tick(&mut self, host: &mut dyn Host, now: i64) {
        // A pump that stopped ticking was broken or unloaded.
        let pumps = self.pumps.len();
        self.pumps.retain(|_, pump| (0..=2).contains(&(now - pump.seen)));
        if self.dirty || self.pumps.len() != pumps {
            self.lay(host, now);
        } else if now - self.refreshed >= REFRESH {
            self.refresh(host, now);
        }

        let mut offers: BTreeMap<Face, (Arc<str>, i32)> = BTreeMap::new();
        for at in self.net.inlets() {
            let Some(end) = self.ends.get(&at) else { continue };
            let offer = if end.open {
                open_pipe::offer(&*host, &self.open, end)
            } else {
                fluids::contents(host, end.handler, direction(end.face))
            };
            if let Some((fluid, amount)) = offer.filter(|(_, amount)| *amount > 0) {
                offers.insert(at, (fluid.into(), amount));
            }
        }
        // What the gates let in, of the fluids there are.
        let fluids: BTreeSet<Arc<str>> = if self.gates.is_empty() {
            BTreeSet::new()
        } else {
            offers.values().map(|(fluid, _)| fluid.clone()).collect()
        };
        for gate in &self.gates {
            for fluid in &fluids {
                self.passes
                    .entry((*gate, fluid.clone()))
                    .or_insert_with(|| fluids::passes(&*host, *gate, fluid));
            }
        }
        let (gates, passes) = (&self.gates, &self.passes);
        let step = self.net.step(
            |at| offers.get(&at).map(|(fluid, _)| fluid.clone()),
            |pos, fluid| !gates.contains(&pos) || passes.get(&(pos, fluid.into())).copied().unwrap_or(false),
        );

        if !step.changed.is_empty() {
            self.changed = now;
        }
        for pos in step.changed.into_iter().map(|(pos, _)| pos).collect::<BTreeSet<_>>() {
            if self.glass.contains(&pos) {
                self.show(host, now, pos);
            }
        }
        for (pos, a, b) in step.meetings {
            meet(host, pos, &a, &b);
        }
        for (at, (fluid, amount)) in offers {
            self.transfer(host, at, &fluid, amount);
        }
    }

    /// `FluidNetwork.tick`'s transfer from the source at the inlet `at`: up to its `transferSpeed`, shared among the ends
    /// its fluid has got to by how much room each has.
    fn transfer(&mut self, host: &mut dyn Host, at: Face, fluid: &str, have: i32) {
        if self.net.flow(at).is_none_or(|flow| &*flow.fluid != fluid) {
            return;
        }
        let Some(source) = self.ends.get(&at).copied() else { return };
        let targets: Vec<Endpoint> = self
            .net
            .outlets(at)
            .iter()
            .filter_map(|out| self.ends.get(out).copied())
            .filter(|target| target.handler != source.handler)
            .collect();
        if targets.is_empty() {
            return;
        }
        let want = transfer_speed(self.net.pressure(at)).min(have);
        let rooms: Vec<i32> = targets
            .iter()
            .map(|target| {
                if target.open {
                    open_pipe::room(host, &self.open, target, fluid)
                } else {
                    fluids::room(host, target.handler, direction(target.face), fluid)
                }
            })
            .collect();
        let given = distribute(want, &rooms);
        let total: i32 = given.iter().sum();
        if total <= 0 {
            return;
        }
        let face = direction(source.face);
        let extracted = if source.open {
            open_pipe::draw(host, &mut self.open, &source, total)
        } else {
            let dimension = host.dimension();
            host.fluid_extract(dimension, source.handler, face, total)
        };
        let Some((taken, amount)) = extracted else { return };
        let mut remaining = amount;
        for (target, share) in targets.iter().zip(&given) {
            let share = (*share).min(remaining);
            if share <= 0 {
                continue;
            }
            remaining -= if target.open {
                open_pipe::pour(host, &mut self.open, target, &taken, share)
            } else {
                share - host.fluid_insert(target.handler, direction(target.face), &taken, share)
            };
        }
        if remaining > 0 {
            // What no target took goes back where it came from.
            if source.open {
                open_pipe::give_back(&mut self.open, &source, &taken, remaining);
            } else {
                host.fluid_insert(source.handler, face, &taken, remaining);
            }
        }
    }

    /// The drip of an open end with a flow, for its pump's data.
    fn drip_at(&self, end: &Endpoint) -> Option<Tag> {
        let (pipe, face) = end.pipe_face();
        let flow = self.net.flow((pipe, face))?;
        let mut drip = Compound::new();
        drip.insert("Pos".into(), Tag::IntArray(pipe.to_vec()));
        drip.insert("Face".into(), Tag::String(face.name().into()));
        drip.insert("Fluid".into(), Tag::String((&*flow.fluid).into()));
        drip.insert("In".into(), Tag::Byte(flow.inbound.into()));
        Some(Tag::Compound(drip))
    }

    /// Tells the glass pipe at `pos` its flows, unless it has them.
    fn show(&self, host: &mut dyn Host, now: i64, pos: Pos) {
        let Some(entity) = host.mod_block_entity(pos).filter(|e| e.id == GLASS_FLUID_PIPE) else { return };
        let had = read(&entity.nbt);
        let flows: Vec<Shown> = Dir::ALL
            .into_iter()
            .filter_map(|face| {
                let flow = self.net.flow((pos, face))?;
                // A flow already seen there goes on as it was.
                let same = |s: &&Shown| s.face == face && *s.fluid == *flow.fluid && s.inbound == flow.inbound;
                Some(had.iter().find(same).cloned().unwrap_or_else(|| Shown {
                    face,
                    fluid: flow.fluid.to_string(),
                    inbound: flow.inbound,
                    since: if flow.complete() { now - LONG_AGO } else { now },
                    speed: flow_speed(self.net.pressure((pos, face))),
                }))
            })
            .collect();
        if flows != had {
            host.change_mod_block_entity(pos, &mut |entity| write(&mut entity.nbt, &flows));
            host.block_entity_sync(pos);
        }
    }
}

/// `FluidReactions.handlePipeFlowCollision`: a pipe two fluids came into breaks, and may turn into what they make.
fn meet(host: &mut dyn Host, pos: Pos, a: &str, b: &str) {
    super::advancements::award_now(host, pos, create_kinetics::rules::advancements::CROSS_STREAMS);
    host.destroy_block(pos, None, false);
    if let Some(state) = rules::meeting(a, b).and_then(|block| host.default_state(block)) {
        let dimension = host.dimension();
        host.set_block(dimension, pos, state, util::UPDATE_ALL);
    }
}

/// Writes the ends that drip into the pump's own data, when they changed.
pub fn drip(host: &mut dyn Host, pump: Pos, nbt: &mut Compound, drips: Vec<Tag>) {
    let tag = Tag::List(drips);
    let same = match util::get(nbt, DRIPS) {
        Some(held) => *held == tag,
        None => tag == Tag::List(Vec::new()),
    };
    if !same {
        nbt.insert(DRIPS.into(), tag);
        host.block_entity_sync(pump);
    }
}

// --- the saved state ---------------------------------------------------------------------------------------

fn text(nbt: &Compound, key: &str) -> Option<String> {
    match util::get(nbt, key) {
        Some(Tag::String(value)) => Some(value.to_string_lossy().to_string()),
        _ => None,
    }
}

fn position(nbt: &Compound, key: &str) -> Option<Pos> {
    match util::get(nbt, key) {
        Some(Tag::IntArray(pos)) => pos.as_slice().try_into().ok(),
        _ => None,
    }
}

fn compounds<'a>(nbt: &'a Compound, key: &str) -> impl Iterator<Item = &'a Compound> {
    let list = match util::get(nbt, key) {
        Some(Tag::List(list)) => list.as_slice(),
        _ => &[],
    };
    list.iter().filter_map(|tag| match tag {
        Tag::Compound(compound) => Some(compound),
        _ => None,
    })
}

fn read(nbt: &Compound) -> Vec<Shown> {
    compounds(nbt, FLOW)
        .filter_map(|flow| {
            let Some(Tag::Float(speed)) = util::get(flow, "Speed") else { return None };
            Some(Shown {
                face: Dir::from_name(&text(flow, "Face")?)?,
                fluid: text(flow, "Fluid")?,
                inbound: matches!(util::get(flow, "In"), Some(Tag::Byte(1))),
                since: util::long(flow, "Since"),
                speed: f32::from_bits(*speed),
            })
        })
        .collect()
}

/// Whether anything runs through the pipe (`PipeConnection.hasFlow`).
pub(crate) fn has_flow(nbt: &Compound) -> bool {
    !read(nbt).is_empty()
}

fn write(nbt: &mut Compound, flows: &[Shown]) {
    let list = flows
        .iter()
        .map(|flow| {
            let mut tag = Compound::new();
            tag.insert("Face".into(), Tag::String(flow.face.name().into()));
            tag.insert("Fluid".into(), Tag::String(flow.fluid.as_str().into()));
            tag.insert("In".into(), Tag::Byte(flow.inbound.into()));
            tag.insert("Since".into(), Tag::Long(flow.since));
            tag.insert("Speed".into(), Tag::Float(flow.speed.to_bits()));
            Tag::Compound(tag)
        })
        .collect();
    nbt.insert(FLOW.into(), Tag::List(list));
}

/// A client merges an update tag into what it has, so an empty list is sent too.
fn copy(tag: &mut Compound, nbt: &Compound, key: &str) {
    if let Some(value) = util::get(nbt, key) {
        tag.insert(key.into(), value.clone());
    }
}

/// A glass pipe's flows into its update tag.
pub fn copy_flow(tag: &mut Compound, nbt: &Compound) {
    copy(tag, nbt, FLOW);
}

/// A pump's dripping ends into its update tag.
pub fn copy_drips(tag: &mut Compound, nbt: &Compound) {
    copy(tag, nbt, DRIPS);
}

// --- the client --------------------------------------------------------------------------------------------

/// `TransparentStraightPipeRenderer`. Answers whether the stream is at rest, so the draw can be kept.
pub fn draw(host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) -> bool {
    let flows = read(&event.entity.nbt);
    let now = event.draw.game_time;
    for (bounds, fluid) in rules::boxes(&flows, now, event.draw.partial) {
        fluids::draw_fluid(host, &mut *event.draw, fluid, 1000, bounds, true);
    }
    rules::at_rest(&flows, now)
}

/// `PipeConnection.MAX_PARTICLE_RENDER_DISTANCE`.
const SEEN: f64 = 20.0;

/// Whether a block entity of `id` ticks on the client for its drops.
pub(crate) fn listens(id: &str) -> bool {
    id == MECHANICAL_PUMP
}

/// The sprite and tint of a drop (`FluidStackParticle`: the still texture at 0.8 of the tint); a fluid with no texture
/// of the game's is water in its colour, as a potion is.
pub(super) fn drop_look(fluid: &str) -> (&'static str, u32) {
    let (sprite, tint) = match fluid {
        "minecraft:lava" => ("block/lava_still", 0xFF_FFFF),
        fluid_rules::WATER => ("block/water_still", 0x3F_76E4),
        _ => {
            let potion = potion_fluid::parse(fluid);
            let colour = potion.map_or_else(|| fluid_rules::tint(fluid), |p| open_rules::potion_colour(p.potion.as_deref()));
            ("block/water_still", colour)
        }
    };
    let dim = |shift: u32| ((tint >> shift & 255) * 4 / 5) << shift;
    (sprite, 0xFF00_0000 | dim(16) | dim(8) | dim(0))
}

/// A pump's client tick: a drop at each of its open ends with a flow (`spawnPouringLiquid`).
pub(crate) fn observe(host: &mut dyn mod_api::ClientHost, event: &mod_api::BlockEntityClientTickEvent<'_>) {
    if event.entity.id() != MECHANICAL_PUMP {
        return;
    }
    let drips: Vec<(Pos, Dir, bool, String)> = compounds(&event.entity.nbt, DRIPS)
        .filter_map(|drip| {
            let face = Dir::from_name(&text(drip, "Face")?)?;
            let inbound = matches!(util::get(drip, "In"), Some(Tag::Byte(1)));
            Some((position(drip, "Pos")?, face, inbound, text(drip, "Fluid")?))
        })
        .collect();
    if drips.is_empty() {
        return;
    }
    let Some(eye) = host.camera_entity().and_then(|camera| camera.position(&*host)) else { return };
    for (pipe, face, inbound, fluid) in drips {
        let centre = util::centre(pipe);
        if (0..3).map(|i| (eye[i] - centre[i]).powi(2)).sum::<f64>() > SEEN * SEEN {
            continue;
        }
        let (at, motion) = open_rules::drop(pipe, face, inbound, [(); 4].map(|()| util::random_unit()));
        let (sprite, tint) = drop_look(&fluid);
        crate::compat::add_client_tinted_particle(host, sprite, tint, at, motion);
    }
}

// --- the hooks ---------------------------------------------------------------------------------------------

struct PipeFlow;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(PipeFlow)
}

impl Hooks for PipeFlow {
    /// A glass pipe no pump feeds any more, when none was left to tell it.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != GLASS_FLUID_PIPE {
            return;
        }
        let pos = event.pos;
        let salt = i64::from(pos[0]) + 3 * i64::from(pos[1]) + 7 * i64::from(pos[2]);
        if (util::game_time(host) + salt).rem_euclid(REFRESH) != 0 || read(&event.entity.nbt).is_empty() {
            return;
        }
        let now = util::game_time(host);
        // The pumps of a level that just opened haven't said what they reach yet: they do within this tick or the next.
        let fed = with(host.dimension(), |pipes| {
            if pipes.ticked == 0 {
                pipes.ticked = now;
            }
            now - pipes.ticked <= 2 && (pipes.net.has(pos) || pipes.pumps.is_empty())
        });
        if !fed {
            write(&mut event.entity.nbt, &[]);
            host.block_entity_sync(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipes_flows_are_read_back_as_they_were_written() {
        let flows = [
            Shown { face: Dir::West, fluid: "minecraft:water".into(), inbound: true, since: 1_234_567, speed: 0.28 },
            Shown { face: Dir::East, fluid: "create:tea".into(), inbound: false, since: -5, speed: 1.0 },
        ];
        let mut nbt = Compound::new();
        write(&mut nbt, &flows);
        assert_eq!(read(&nbt), flows);
        write(&mut nbt, &[]);
        let mut tag = Compound::new();
        copy_flow(&mut tag, &nbt);
        assert!(read(&nbt).is_empty() && util::has(&tag, FLOW));
    }

    #[test]
    fn drops_have_their_fluids_colour() {
        assert_eq!(drop_look("minecraft:water"), ("block/water_still", 0xFF32_5EB6));
        assert_eq!(drop_look("minecraft:lava"), ("block/lava_still", 0xFFCC_CCCC));
        assert_ne!(drop_look("create:tea").1, drop_look("neoforge:milk").1);
    }
}
