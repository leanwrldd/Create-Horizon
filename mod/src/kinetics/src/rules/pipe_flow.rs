//! The fluid in the pipes: which pipe faces it has come to, which way it goes there, which ends the fluid of a tank gets
//! to, and the stream a Glass Fluid Pipe shows. All pumps of a level share one [`Net`], so what one pushes into a pipe
//! the next pulls on, and two on one line add up. No game types.
//!
//! Ported from Create `content/fluids/PipeConnection` (`manageFlows`, `tickFlowProgress`),
//! `FluidTransportBehaviour.tick`, `FluidNetwork.tick` (which ends it finds), `FluidReactions` (fluids meeting in a pipe),
//! `pipes/TransparentStraightPipeRenderer` and `foundation/fluid/FluidRenderer.renderFluidStream`.
//!
//! Known differences from Create: all pipes step together, from what they held the tick before; a face two pumps press
//! on equally hard from both sides carries nothing; the ends are looked for anew each tick, so there is no pause of two
//! ticks before a changed network carries on. The stream is one box of the still texture where Create draws the flowing one.

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::sync::Arc;

use crate::Dir;
use crate::rules::fluids::{LAVA, WATER};
use crate::rules::open_pipe;
use crate::rules::pump::{Pos, flow_speed};

/// A face of a pipe or of the pump under a pump's pressure (`PipeConnection.pressure`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub pos: Pos,
    pub face: Dir,
    /// Whether the pressure drives fluid into the block through this face.
    pub inbound: bool,
    pub pressure: f32,
}

/// `PipeConnection.Flow`.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub fluid: Arc<str>,
    pub inbound: bool,
    pub progress: f32,
}

impl Flow {
    pub fn complete(&self) -> bool {
        self.progress >= 1.0
    }
}

pub type Face = (Pos, Dir);

/// `PipeConnection`: a face under pressure.
#[derive(Clone, Debug)]
struct Connection {
    at: Face,
    /// The pressure into the block and out of it, from all pumps.
    inward: f32,
    outward: f32,
    /// The face it touches, when that is in the net too.
    beyond: Option<usize>,
    /// The faces of the same block, itself among them.
    block: Range<usize>,
    flow: Option<Flow>,
}

impl Connection {
    /// `comparePressure`: `Some(true)` into the block.
    fn inbound(&self) -> Option<bool> {
        (self.inward != self.outward).then_some(self.inward > self.outward)
    }

    fn pressure(&self) -> f32 {
        self.inward.max(self.outward)
    }
}

/// What a tick changed.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    /// The faces whose flow started, stopped or turned round.
    pub changed: Vec<Face>,
    /// The blocks two fluids came into.
    pub meetings: Vec<(Pos, Arc<str>, Arc<str>)>,
}

/// Every pipe face under pressure in a level, and the flow at it.
#[derive(Clone, Debug, Default)]
pub struct Net(Vec<Connection>);

fn beyond((pos, face): Face) -> Face {
    let n = face.normal();
    ([pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]], face.opposite())
}

impl Net {
    fn find(&self, at: Face) -> Option<usize> {
        self.0.binary_search_by_key(&at, |c| c.at).ok()
    }

    /// Lays the net out anew for what the pumps reach now. A flow stays where there still is pressure; answers the faces
    /// that lost theirs.
    pub fn lay(&mut self, reaches: impl IntoIterator<Item = Reach>) -> Vec<Face> {
        let mut pressures: BTreeMap<Face, [f32; 2]> = BTreeMap::new();
        for reach in reaches {
            pressures.entry((reach.pos, reach.face)).or_default()[usize::from(!reach.inbound)] += reach.pressure;
        }
        let mut lost = Vec::new();
        let mut flows: BTreeMap<Face, Flow> = BTreeMap::new();
        for connection in std::mem::take(&mut self.0) {
            let Some(flow) = connection.flow else { continue };
            if pressures.contains_key(&connection.at) {
                flows.insert(connection.at, flow);
            } else {
                lost.push(connection.at);
            }
        }
        self.0 = pressures
            .into_iter()
            .map(|(at, [inward, outward])| Connection {
                at,
                inward,
                outward,
                beyond: None,
                block: 0..0,
                flow: flows.remove(&at),
            })
            .collect();
        let mut start = 0;
        for i in 0..self.0.len() {
            if self.0[i].at.0 != self.0[start].at.0 {
                start = i;
            }
            let end = i + 1;
            for connection in &mut self.0[start..end] {
                connection.block = start..end;
            }
            self.0[i].beyond = self.find(beyond(self.0[i].at));
        }
        lost
    }

    pub fn flow(&self, at: Face) -> Option<&Flow> {
        self.0[self.find(at)?].flow.as_ref()
    }

    pub fn has(&self, pos: Pos) -> bool {
        self.0.binary_search_by(|c| c.at.0.cmp(&pos)).is_ok()
    }

    /// The pressure on a face, whichever way it goes.
    pub fn pressure(&self, at: Face) -> f32 {
        self.find(at).map_or(0.0, |i| self.0[i].pressure())
    }

    /// The faces fluid is drawn in through from outside the net.
    pub fn inlets(&self) -> impl Iterator<Item = Face> {
        self.0.iter().filter(|c| c.beyond.is_none() && c.inbound() == Some(true)).map(|c| c.at)
    }

    pub fn blocks(&self) -> impl Iterator<Item = Pos> {
        self.0.iter().enumerate().filter(|(i, c)| c.block.start == *i).map(|(_, c)| c.at.0)
    }

    /// `getProvidedFluid` of a block's faces: what flows in, through which face when that is the only one (a lone source
    /// isn't given its own fluid back), and another fluid that came in too.
    fn within(&self, block: Range<usize>) -> (Option<(&Arc<str>, Option<usize>)>, Option<&Arc<str>>) {
        let mut found: Option<(&Arc<str>, Option<usize>)> = None;
        for i in block {
            let Some(flow) = self.0[i].flow.as_ref().filter(|f| f.inbound && f.complete()) else { continue };
            match &mut found {
                None => found = Some((&flow.fluid, Some(i))),
                Some((first, single)) if **first == flow.fluid => *single = None,
                Some(_) => return (found, Some(&flow.fluid)),
            }
        }
        (found, None)
    }

    /// One tick. `given` is what the tank or open end past an inlet holds, `passes` whether a pipe lets a fluid in
    /// (`canPullFluidFrom`).
    pub fn step(
        &mut self,
        given: impl Fn(Face) -> Option<Arc<str>>,
        passes: impl Fn(Pos, &str) -> bool,
    ) -> Step {
        let mut step = Step::default();
        // `flipFlowsIfPressureReversed`: what has come all the way turns round, the rest starts again.
        for connection in &mut self.0 {
            let way = connection.inbound();
            if let Some(flow) = &mut connection.flow
                && way != Some(flow.inbound)
            {
                step.changed.push(connection.at);
                match way {
                    Some(way) if flow.complete() => flow.inbound = way,
                    _ => connection.flow = None,
                }
            }
        }
        let mut provided: Vec<Option<Arc<str>>> = vec![None; self.0.len()];
        for (i, connection) in self.0.iter().enumerate() {
            if connection.block.start == i {
                let (within, other) = self.within(connection.block.clone());
                if let (Some((first, _)), Some(other)) = (within, other) {
                    step.meetings.push((connection.at.0, first.clone(), other.clone()));
                }
                if let Some((fluid, single)) = within {
                    for face in connection.block.clone() {
                        if self.0[face].inbound() == Some(false) && single != Some(face) {
                            provided[face] = Some(fluid.clone());
                        }
                    }
                }
            }
            if connection.inbound() == Some(true) {
                let fluid = match connection.beyond {
                    Some(next) => {
                        self.0[next].flow.as_ref().filter(|f| !f.inbound && f.complete()).map(|f| f.fluid.clone())
                    }
                    None => given(connection.at),
                };
                provided[i] = fluid.filter(|fluid| passes(connection.at.0, fluid));
            }
        }
        for (connection, provided) in self.0.iter_mut().zip(provided) {
            let Some(inbound) = connection.inbound() else { continue };
            match (&connection.flow, provided) {
                (None, Some(fluid)) => {
                    connection.flow = Some(Flow { fluid, inbound, progress: 0.0 });
                    step.changed.push(connection.at);
                }
                (Some(flow), provided) if provided.as_ref() != Some(&flow.fluid) => {
                    connection.flow = None;
                    step.changed.push(connection.at);
                }
                _ => {}
            }
            let speed = flow_speed(if inbound { connection.inward } else { connection.outward });
            if let Some(flow) = &mut connection.flow {
                flow.progress = (flow.progress + speed).min(1.0);
            }
        }
        step
    }

    /// `FluidNetwork.tick`: the outlets the fluid coming in at the inlet `from` has got to, nearest first.
    pub fn outlets(&self, from: Face) -> Vec<Face> {
        let mut found = Vec::new();
        let carries = |i: usize, inbound: bool| self.0[i].flow.as_ref().filter(|f| f.complete() && f.inbound == inbound);
        let Some(start) = self.find(from) else { return found };
        let Some(fluid) = carries(start, true).map(|f| &f.fluid) else { return found };
        let mut seen = vec![false; self.0.len()];
        let mut queue = VecDeque::from([start]);
        seen[self.0[start].block.start] = true;
        while let Some(entry) = queue.pop_front() {
            for out in self.0[entry].block.clone() {
                if out == entry || carries(out, false).is_none_or(|f| f.fluid != *fluid) {
                    continue;
                }
                match self.0[out].beyond {
                    None => found.push(self.0[out].at),
                    Some(next) if carries(next, true).is_some_and(|f| f.fluid == *fluid) => {
                        let block = self.0[next].block.start;
                        if !std::mem::replace(&mut seen[block], true) {
                            queue.push_back(next);
                        }
                    }
                    Some(_) => {}
                }
            }
        }
        found
    }
}

/// `FluidReactions.handlePipeFlowCollisionFallback`: the block a pipe turns into where two fluids meet in it; it breaks
/// either way.
pub fn meeting(a: &str, b: &str) -> Option<&'static str> {
    match (a, b) {
        (WATER, LAVA) | (LAVA, WATER) => Some("minecraft:cobblestone"),
        (LAVA, other) | (other, LAVA) => open_pipe::lava_interaction(other),
        _ => None,
    }
}

/// A flow at a face as a pipe shows it: how far along it is follows from when it began.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub face: Dir,
    pub fluid: String,
    pub inbound: bool,
    /// The game time of its first tick.
    pub since: i64,
    pub speed: f32,
}

impl Shown {
    /// `LerpedFloat.getValue(partialTicks)` of its progress.
    pub fn progress(&self, now: i64, partial: f32) -> f32 {
        (((now - self.since) as f32 + partial) * self.speed).clamp(0.0, 1.0)
    }
}

/// Half the stream's width (`TransparentStraightPipeRenderer`: `3 / 16f`).
pub const RADIUS: f32 = 3.0 / 16.0;

/// Where along its axis a flow through `face` has fluid, in blocks from the block's low corner: an inbound one from its
/// face to the middle, an outbound one from the middle to its face.
fn span(face: Dir, inbound: bool, progress: f32) -> [f32; 2] {
    let positive = face.normal().iter().sum::<i32>() > 0;
    let (from, to) = if inbound { (0.0, 0.5 * progress) } else { (0.5, 0.5 + 0.5 * progress) };
    // An inbound flow runs away from its face, an outbound one towards it.
    if positive == inbound { [1.0 - to, 1.0 - from] } else { [from, to] }
}

/// `renderSafe`: the boxes of fluid in a pipe, `[x0, y0, z0, x1, y1, z1]` in blocks. Halves of one fluid that touch are
/// one box, so nothing shows where they meet.
pub fn boxes(flows: &[Shown], now: i64, partial: f32) -> Vec<([f32; 6], &str)> {
    let mut spans: Vec<(usize, [f32; 2], &str)> = Vec::new();
    for flow in flows {
        let progress = flow.progress(now, partial);
        if progress <= 0.0 {
            continue;
        }
        let axis = flow.face.axis().index();
        let [from, to] = span(flow.face, flow.inbound, progress);
        match spans.iter_mut().find(|(a, s, fluid)| *a == axis && *fluid == flow.fluid && from <= s[1] && to >= s[0]) {
            Some((_, joined, _)) => *joined = [joined[0].min(from), joined[1].max(to)],
            None => spans.push((axis, [from, to], &flow.fluid)),
        }
    }
    spans
        .into_iter()
        .map(|(axis, [from, to], fluid)| {
            let mut bounds = [0.5 - RADIUS, 0.5 - RADIUS, 0.5 - RADIUS, 0.5 + RADIUS, 0.5 + RADIUS, 0.5 + RADIUS];
            bounds[axis] = from;
            bounds[axis + 3] = to;
            (bounds, fluid)
        })
        .collect()
}

/// Whether every flow has come all the way, so what is drawn no longer changes.
pub fn at_rest(flows: &[Shown], now: i64) -> bool {
    flows.iter().all(|flow| flow.progress(now, 0.0) >= 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight line of pipes from x = `from` to `to`, pressed east.
    fn line(from: i32, to: i32, pressure: f32) -> Vec<Reach> {
        (from..=to)
            .flat_map(|x| {
                let at = |face, inbound| Reach { pos: [x, 0, 0], face, inbound, pressure };
                [at(Dir::West, true), at(Dir::East, false)]
            })
            .collect()
    }

    fn net(reaches: Vec<Reach>) -> Net {
        let mut net = Net::default();
        net.lay(reaches);
        net
    }

    /// The western face at `x` is against a tank of `fluid`.
    fn tank_at(x: i32, fluid: &'static str) -> impl Fn(Face) -> Option<Arc<str>> {
        move |at| (at == ([x, 0, 0], Dir::West)).then(|| fluid.into())
    }

    fn all(_: Pos, _: &str) -> bool {
        true
    }

    fn run(net: &mut Net, ticks: usize, given: impl Fn(Face) -> Option<Arc<str>>) {
        for _ in 0..ticks {
            net.step(&given, all);
        }
    }

    #[test]
    fn fluid_goes_from_face_to_face_and_reaches_the_end() {
        let mut net = net(line(-1, 1, 256.0));
        // At full speed a face takes a tick.
        assert_eq!(net.step(tank_at(-1, WATER), all).changed, [([-1, 0, 0], Dir::West)]);
        assert!(net.flow(([-1, 0, 0], Dir::East)).is_none());
        assert_eq!(net.step(tank_at(-1, WATER), all).changed, [([-1, 0, 0], Dir::East)]);
        run(&mut net, 3, tank_at(-1, WATER));
        assert!(net.outlets(([-1, 0, 0], Dir::West)).is_empty());
        run(&mut net, 1, tank_at(-1, WATER));
        assert_eq!(net.outlets(([-1, 0, 0], Dir::West)), [([1, 0, 0], Dir::East)]);
        assert_eq!(net.step(tank_at(-1, WATER), all), Step::default());
        assert_eq!(net.inlets().collect::<Vec<_>>(), [([-1, 0, 0], Dir::West)]);
        assert_eq!(net.blocks().count(), 3);
    }

    #[test]
    fn a_slow_pump_fills_a_face_over_many_ticks() {
        let mut net = net(line(0, 0, 4.0));
        let at = ([0, 0, 0], Dir::West);
        run(&mut net, 15, tank_at(0, WATER));
        assert!(!net.flow(at).unwrap().complete());
        run(&mut net, 2, tank_at(0, WATER));
        assert!(net.flow(at).unwrap().complete());
    }

    #[test]
    fn an_emptied_tank_lets_the_pipes_run_dry_from_its_side() {
        let mut net = net(line(-1, 1, 256.0));
        run(&mut net, 6, tank_at(-1, WATER));
        assert_eq!(net.step(|_| None, all).changed, [([-1, 0, 0], Dir::West)]);
        assert_eq!(net.step(|_| None, all).changed, [([-1, 0, 0], Dir::East)]);
        assert!(net.flow(([1, 0, 0], Dir::East)).is_some());
        assert!(net.outlets(([-1, 0, 0], Dir::West)).is_empty());
    }

    #[test]
    fn a_filter_lets_nothing_past_and_no_pressure_leaves_nothing() {
        let mut net = net(line(-1, 1, 256.0));
        for _ in 0..8 {
            net.step(tank_at(-1, WATER), |pos, _| pos != [1, 0, 0]);
        }
        assert!(net.flow(([0, 0, 0], Dir::East)).is_some());
        assert!(net.flow(([1, 0, 0], Dir::West)).is_none());
        assert_eq!(net.lay(Vec::new()).len(), 4);
        assert!(!net.has([0, 0, 0]));
    }

    #[test]
    fn one_pump_hands_on_to_the_next() {
        // The first pushes as far as x = 3, the second pulls from there on: pipes neither reaches alone.
        let mut reaches = line(0, 3, 256.0);
        let mut net = net(reaches.clone());
        run(&mut net, 20, tank_at(0, WATER));
        assert_eq!(net.outlets(([0, 0, 0], Dir::West)), [([3, 0, 0], Dir::East)]);
        reaches.extend(line(3, 6, 256.0));
        // What already flows goes on, and the shared pipe has the pressure of both.
        assert!(net.lay(reaches).is_empty());
        assert!(net.flow(([3, 0, 0], Dir::East)).unwrap().complete());
        assert_eq!(net.pressure(([3, 0, 0], Dir::East)), 512.0);
        run(&mut net, 6, tank_at(0, WATER));
        assert_eq!(net.outlets(([0, 0, 0], Dir::West)), [([6, 0, 0], Dir::East)]);
    }

    #[test]
    fn the_stronger_of_two_opposed_pumps_wins_and_equals_stop() {
        let back = |pressure| line(0, 2, pressure).into_iter().map(|r| Reach { inbound: !r.inbound, ..r });
        let mut net = net(line(0, 2, 64.0).into_iter().chain(back(32.0)).collect());
        run(&mut net, 60, tank_at(0, WATER));
        assert_eq!(net.outlets(([0, 0, 0], Dir::West)), [([2, 0, 0], Dir::East)]);
        net.lay(line(0, 2, 64.0).into_iter().chain(back(64.0)));
        assert_eq!(net.step(tank_at(0, WATER), all).changed.len(), 6);
        assert_eq!(net.inlets().count(), 0);
    }

    #[test]
    fn a_reversed_pump_turns_the_whole_flows_round() {
        let mut net = net(line(0, 0, 256.0));
        run(&mut net, 3, tank_at(0, WATER));
        net.lay(line(0, 0, 256.0).into_iter().map(|r| Reach { inbound: !r.inbound, ..r }));
        net.step(|at| (at == ([0, 0, 0], Dir::East)).then(|| WATER.into()), all);
        assert!(net.flow(([0, 0, 0], Dir::East)).unwrap().inbound);
    }

    #[test]
    fn a_branch_gives_both_ends_and_a_ring_ends_the_search() {
        let at = |pos, face, inbound| Reach { pos, face, inbound, pressure: 256.0 };
        // A tee: in from the west, out at the top and into a pipe to the east that comes back round above.
        let reaches = vec![
            at([0, 0, 0], Dir::West, true),
            at([0, 0, 0], Dir::Up, false),
            at([0, 0, 0], Dir::East, false),
            at([1, 0, 0], Dir::West, true),
            at([1, 0, 0], Dir::Up, false),
            at([1, 1, 0], Dir::Down, true),
            at([1, 1, 0], Dir::West, false),
            at([1, 1, 0], Dir::East, false),
            at([0, 1, 0], Dir::Down, true),
            at([0, 1, 0], Dir::East, true),
            at([0, 1, 0], Dir::North, false),
        ];
        let mut net = net(reaches);
        run(&mut net, 12, tank_at(0, WATER));
        assert_eq!(
            net.outlets(([0, 0, 0], Dir::West)),
            [([0, 1, 0], Dir::North), ([1, 1, 0], Dir::East)]
        );
    }

    #[test]
    fn two_fluids_that_come_into_one_pipe_meet() {
        let mut reaches = line(0, 0, 256.0);
        reaches.push(Reach { pos: [0, 0, 0], face: Dir::Up, inbound: true, pressure: 256.0 });
        let mut net = net(reaches);
        let given = |at: Face| match at.1 {
            Dir::West => Some(WATER.into()),
            _ => Some(LAVA.into()),
        };
        assert!(net.step(given, all).meetings.is_empty());
        let meetings = net.step(given, all).meetings;
        assert_eq!(meetings, [([0, 0, 0], LAVA.into(), WATER.into())]);
        assert_eq!(meeting(LAVA, WATER), Some("minecraft:cobblestone"));
        assert_eq!(meeting("create:honey", LAVA), Some("create:limestone"));
        assert_eq!(meeting("create:honey", WATER), None);
    }

    fn shown(face: Dir, inbound: bool, since: i64) -> Shown {
        Shown { face, fluid: WATER.to_owned(), inbound, since, speed: 0.1 }
    }

    #[test]
    fn a_stream_grows_from_the_face_it_comes_in_by() {
        let flows = [shown(Dir::West, true, 100), shown(Dir::East, false, 110)];
        assert!(boxes(&flows, 100, 0.0).is_empty());
        let (at, _) = boxes(&flows, 104, 0.5)[0];
        assert_eq!((at[0], at[1]), (0.0, 0.5 - RADIUS));
        assert!((at[3] - 0.225).abs() < 1e-5);
        // Past the middle the two halves are one.
        let both = boxes(&flows, 115, 0.0);
        assert_eq!(both.len(), 1);
        assert!((both[0].0[3] - 0.75).abs() < 1e-5);
        assert!(!at_rest(&flows, 115) && at_rest(&flows, 120));
        assert_eq!(boxes(&flows, 500, 0.0)[0].0[0..4], [0.0, 0.5 - RADIUS, 0.5 - RADIUS, 1.0]);
    }

    #[test]
    fn a_stream_going_down_starts_at_the_top() {
        let flows = [shown(Dir::Up, true, 0)];
        let (at, _) = boxes(&flows, 5, 0.0)[0];
        assert_eq!((at[1], at[4]), (0.75, 1.0));
        let out = [shown(Dir::Down, false, 0)];
        let (at, _) = boxes(&out, 5, 0.0)[0];
        assert_eq!((at[1], at[4]), (0.25, 0.5));
    }
}
