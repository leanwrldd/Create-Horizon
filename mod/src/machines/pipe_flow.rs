//! The fluid seen in a pump's pipes (`rules/pipe_flow.rs`): the stream a Glass Fluid Pipe shows
//! (`TransparentStraightPipeRenderer`) and the drops at an open pipe end (`PipeConnection.spawnParticles`).
//!
//! The pump steps the flows on the server. A glass pipe is told only when a flow in it starts, stops or turns round
//! (`Flow`, `FlowPump`), and a client works out how far it has come from the time it began. The pump itself carries which
//! of its ends drip (`Drips`), and each client makes the drops.

use std::collections::{BTreeSet, HashMap};

use create_kinetics::Dir;
use create_kinetics::rules::fluids as fluid_rules;
use create_kinetics::rules::open_pipe as open_rules;
use create_kinetics::rules::pipe_flow::{self as rules, Flows, Reach, Shown};
use create_kinetics::rules::potion_fluid;
use create_kinetics::rules::pump::{Cell, Endpoint, Side, flow_speed};

use super::fluids::{self, GLASS_FLUID_PIPE, MECHANICAL_PUMP, direction};
use super::open_pipe;
use crate::compat::{BlockEntitySubmitEvent, BlockEntityTickEvent, Compound, Hooks, Host, Tag};
use crate::{kinetic, util};

type Pos = [i32; 3];

/// A glass pipe's flows, and the pump that makes them.
const FLOW: &str = "Flow";
const OWNER: &str = "FlowPump";
/// The open ends of a pump's network with a flow at them.
const DRIPS: &str = "Drips";
/// How often a glass pipe asks whether its pump still feeds it.
const REFRESH: i64 = 20;
/// Long enough ago for any flow to have come all the way.
const LONG_AGO: i64 = 1000;

/// The pipes of a running pump. Not saved: they fill again after a reload, unseen where the glass still shows its flow.
#[derive(Default)]
pub struct Pipes {
    flows: Flows,
    reaches: Vec<Reach>,
    glass: Vec<Pos>,
    /// The Smart Fluid Pipes with a filter, and what each was asked.
    smart: Vec<Pos>,
    refused: HashMap<(Pos, String), bool>,
    settled: bool,
}

/// The pipe and its face an end is at.
fn pipe_face(end: &Endpoint) -> (Pos, Dir) {
    (util::add(end.handler, end.face.normal()), end.face.opposite())
}

impl Pipes {
    /// What the pump at `pump` reaches now. `running` is whether fluid already gets through: pipes first looked at
    /// then are full at once.
    pub fn look(&mut self, host: &mut dyn Host, pump: Pos, now: i64, running: bool, (pull, push): (&Side, &Side)) {
        self.reaches = pull.reaches.iter().chain(&push.reaches).copied().collect();
        let pipes: BTreeSet<Pos> = self.reaches.iter().map(|r| r.pos).collect();
        let glass: Vec<Pos> = pipes.iter().copied().filter(|p| host.block(*p) == GLASS_FLUID_PIPE).collect();
        self.smart = pipes.into_iter().filter(|p| fluids::is_filtered(&*host, *p)).collect();
        self.refused.clear();
        for gone in std::mem::replace(&mut self.glass, glass) {
            if !self.glass.contains(&gone) {
                clear(host, pump, gone);
            }
        }
        if running {
            for i in 0..self.glass.len() {
                self.show(host, pump, now, self.glass[i]);
            }
        }
    }

    /// Whether the pump at the other end of a glass pipe's `FlowPump` has it in its network.
    pub fn feeds(&self, pipe: Pos) -> bool {
        self.glass.contains(&pipe)
    }

    /// One tick of the flows.
    pub fn tick(
        &mut self,
        host: &mut dyn Host,
        pump: Pos,
        now: i64,
        running: bool,
        open: &open_pipe::Tanks,
        (pull, push): (&Side, &Side),
        nbt: &mut Compound,
    ) {
        let ends: Vec<&Endpoint> = pull.endpoints.iter().chain(&push.endpoints).filter(|e| e.open).collect();
        if self.glass.is_empty() && ends.is_empty() {
            // Nobody sees these.
            (self.flows, self.settled) = (Flows::default(), false);
            drip(host, pump, nbt, Vec::new());
            return;
        }
        let mut offers: Vec<((Pos, Dir), String)> = Vec::new();
        for source in &pull.endpoints {
            let offer = if source.open {
                open_pipe::offer(&*host, open, source)
            } else {
                fluids::contents(host, source.handler, direction(source.face))
            };
            if let Some((fluid, _)) = offer.filter(|(_, amount)| *amount > 0) {
                for pipe in &self.smart {
                    self.refused
                        .entry((*pipe, fluid.clone()))
                        .or_insert_with(|| fluids::classify_for(&mut *host, *pipe, Some(&fluid)) == Cell::Nothing);
                }
                offers.push((pipe_face(source), fluid));
            }
        }
        let given = |pos, face| offers.iter().find(|(at, _)| *at == (pos, face)).map(|(_, fluid)| fluid.clone());
        let refused = &self.refused;
        let passes = |pos, fluid: &str| {
            refused.is_empty() || !refused.get(&(pos, fluid.to_owned())).copied().unwrap_or(false)
        };
        let changed: BTreeSet<Pos> = if running && !self.settled {
            self.flows.settle(&self.reaches, given, passes);
            self.glass.iter().copied().collect()
        } else {
            self.flows.step(&self.reaches, given, passes).into_iter().map(|(pos, _)| pos).collect()
        };
        self.settled = true;
        for pos in changed {
            if self.glass.contains(&pos) {
                self.show(host, pump, now, pos);
            }
        }
        let drips = ends
            .into_iter()
            .filter_map(|end| {
                let (pipe, face) = pipe_face(end);
                let flow = self.flows.get(pipe, face)?;
                let mut drip = Compound::new();
                drip.insert("Pos".into(), Tag::IntArray(pipe.to_vec()));
                drip.insert("Face".into(), Tag::String(face.name().into()));
                drip.insert("Fluid".into(), Tag::String(flow.fluid.as_str().into()));
                drip.insert("In".into(), Tag::Byte(flow.inbound.into()));
                Some(Tag::Compound(drip))
            })
            .collect();
        drip(host, pump, nbt, drips);
    }

    /// The pump stopped.
    pub fn stop(&self, host: &mut dyn Host, pump: Pos) {
        for pipe in &self.glass {
            clear(host, pump, *pipe);
        }
    }

    /// Tells the glass pipe at `pos` its flows, unless it has them or another running pump shows its own there.
    fn show(&self, host: &mut dyn Host, pump: Pos, now: i64, pos: Pos) {
        let Some(entity) = host.mod_block_entity(pos) else { return };
        let had = read(&entity.nbt);
        let owner = owner(&entity.nbt);
        if !had.is_empty() && owner.is_some_and(|other| other != pump && turns(host, other)) {
            return;
        }
        let pressure = |face| self.reaches.iter().find(|r| (r.pos, r.face) == (pos, face)).map_or(0.0, |r| r.pressure);
        let flows: Vec<Shown> = Dir::ALL
            .into_iter()
            .filter_map(|face| {
                let flow = self.flows.get(pos, face)?;
                // A flow already seen there goes on as it was.
                let same = |s: &&Shown| s.face == face && s.fluid == flow.fluid && s.inbound == flow.inbound;
                Some(had.iter().find(same).cloned().unwrap_or_else(|| Shown {
                    face,
                    fluid: flow.fluid.clone(),
                    inbound: flow.inbound,
                    since: if flow.complete() { now - LONG_AGO } else { now },
                    speed: flow_speed(pressure(face)),
                }))
            })
            .collect();
        if flows == had && (had.is_empty() || owner == Some(pump)) {
            return;
        }
        host.change_mod_block_entity(pos, &mut |entity| write(&mut entity.nbt, &flows, pump));
        host.block_entity_sync(pos);
    }
}

/// Takes the flows of `pump` out of the glass pipe at `pos`.
fn clear(host: &mut dyn Host, pump: Pos, pos: Pos) {
    let shows = |e: crate::compat::ModBlockEntity| e.id == GLASS_FLUID_PIPE && owner(&e.nbt) == Some(pump) && !read(&e.nbt).is_empty();
    if host.mod_block_entity(pos).is_some_and(shows) {
        host.change_mod_block_entity(pos, &mut |entity| write(&mut entity.nbt, &[], pump));
        host.block_entity_sync(pos);
    }
}

/// Whether a pump at `pos` turns; one in a chunk that isn't loaded is left alone.
fn turns(host: &dyn Host, pos: Pos) -> bool {
    !host.chunk_is_loaded(host.dimension(), [pos[0] >> 4, pos[2] >> 4])
        || host.mod_block_entity(pos).is_some_and(|e| e.id == MECHANICAL_PUMP && kinetic::speed(&e) != 0.0)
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

fn owner(nbt: &Compound) -> Option<Pos> {
    position(nbt, OWNER)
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

fn write(nbt: &mut Compound, flows: &[Shown], pump: Pos) {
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
    nbt.insert(OWNER.into(), Tag::IntArray(pump.to_vec()));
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
fn drop_look(fluid: &str) -> (&'static str, u32) {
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
    /// A glass pipe whose pump was broken, stopped or cut off while neither could tell the other.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != GLASS_FLUID_PIPE {
            return;
        }
        let pos = event.pos;
        let salt = i64::from(pos[0]) + 3 * i64::from(pos[1]) + 7 * i64::from(pos[2]);
        if (util::game_time(host) + salt).rem_euclid(REFRESH) != 0 || read(&event.entity.nbt).is_empty() {
            return;
        }
        let Some(pump) = owner(&event.entity.nbt) else { return };
        if !turns(&*host, pump) || super::pump::feeds(host.dimension(), pump, pos) == Some(false) {
            write(&mut event.entity.nbt, &[], pump);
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
        write(&mut nbt, &flows, [4, -60, 7]);
        assert_eq!(read(&nbt), flows);
        assert_eq!(owner(&nbt), Some([4, -60, 7]));
        write(&mut nbt, &[], [4, -60, 7]);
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
