//! The fluid seen in a pump's pipes: which pipe faces it has come to, which way it goes there, and the stream a Glass
//! Fluid Pipe shows. No game types.
//!
//! Ported from Create `content/fluids/PipeConnection` (`manageFlows`, `tickFlowProgress`),
//! `FluidTransportBehaviour.tick`, `pipes/TransparentStraightPipeRenderer` and
//! `foundation/fluid/FluidRenderer.renderFluidStream`.
//!
//! Known differences from Create: all pipes of a pump step together, from what they held the tick before; where two
//! fluids meet, the first keeps flowing (Create turns the pipe into stone). The stream is one box of the still texture
//! where Create draws the flowing one.

use std::collections::BTreeMap;

use crate::Dir;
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
    pub fluid: String,
    pub inbound: bool,
    pub progress: f32,
}

impl Flow {
    pub fn complete(&self) -> bool {
        self.progress >= 1.0
    }
}

type Face = (Pos, Dir);

/// The flows of one pump's pipes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flows(BTreeMap<Face, Flow>);

fn beyond((pos, face): Face) -> Face {
    let n = face.normal();
    ([pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]], face.opposite())
}

impl Flows {
    pub fn get(&self, pos: Pos, face: Dir) -> Option<&Flow> {
        self.0.get(&(pos, face))
    }

    /// What flows into a block (`getProvidedFluid`), and through which face when that is the only one: a lone source
    /// isn't given its own fluid back.
    fn within(&self, pos: Pos) -> (Option<String>, Option<Dir>) {
        let mut fluid: Option<String> = None;
        let mut single = None;
        for (&(_, face), flow) in self.0.range((pos, Dir::ALL[0])..=(pos, Dir::ALL[5])) {
            if !flow.inbound || !flow.complete() {
                continue;
            }
            match &fluid {
                None => (fluid, single) = (Some(flow.fluid.clone()), Some(face)),
                Some(first) if *first == flow.fluid => single = None,
                Some(_) => {}
            }
        }
        (fluid, single)
    }

    /// One tick. `given` is what the tank or open end past a face holds, `passes` whether a pipe lets a fluid in
    /// (`canPullFluidFrom`). Answers the faces whose flow started, stopped or turned round.
    pub fn step(
        &mut self,
        reaches: &[Reach],
        given: impl Fn(Pos, Dir) -> Option<String>,
        passes: impl Fn(Pos, &str) -> bool,
    ) -> Vec<Face> {
        let under: BTreeMap<Face, &Reach> = reaches.iter().map(|r| ((r.pos, r.face), r)).collect();
        let mut changed = Vec::new();
        // `flipFlowsIfPressureReversed`, and no pressure, no flow.
        self.0.retain(|face, flow| match under.get(face) {
            Some(reach) if reach.inbound == flow.inbound => true,
            Some(reach) if flow.complete() => {
                flow.inbound = reach.inbound;
                changed.push(*face);
                true
            }
            _ => {
                changed.push(*face);
                false
            }
        });
        let before = self.clone();
        for (&at, reach) in &under {
            let provided = if reach.inbound {
                let next = beyond(at);
                let piped = before.0.get(&next).filter(|f| !f.inbound && f.complete()).map(|f| f.fluid.clone());
                piped.or_else(|| given(at.0, at.1)).filter(|fluid| passes(at.0, fluid))
            } else {
                let (fluid, single) = before.within(at.0);
                fluid.filter(|_| single != Some(at.1))
            };
            match (self.0.get(&at), provided) {
                (None, Some(fluid)) => {
                    self.0.insert(at, Flow { fluid, inbound: reach.inbound, progress: 0.0 });
                    changed.push(at);
                }
                (Some(flow), provided) if provided.as_ref() != Some(&flow.fluid) => {
                    self.0.remove(&at);
                    changed.push(at);
                }
                _ => {}
            }
            if let Some(flow) = self.0.get_mut(&at) {
                flow.progress = (flow.progress + flow_speed(reach.pressure)).min(1.0);
            }
        }
        changed
    }

    /// The flows once nothing changes any more: for a pump that has been running when its pipes are first looked at.
    pub fn settle(
        &mut self,
        reaches: &[Reach],
        given: impl Fn(Pos, Dir) -> Option<String>,
        passes: impl Fn(Pos, &str) -> bool,
    ) {
        for _ in 0..reaches.len() + 2 {
            let changed = self.step(reaches, &given, &passes);
            self.0.values_mut().for_each(|flow| flow.progress = 1.0);
            if changed.is_empty() {
                return;
            }
        }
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

    const WATER: &str = "minecraft:water";

    /// A pump at x = 0 facing east with `n` pipes on each side: a tank past the western ones.
    fn line(n: i32, pressure: f32) -> Vec<Reach> {
        (-n..=n)
            .flat_map(|x| {
                let at = |face, inbound| Reach { pos: [x, 0, 0], face, inbound, pressure };
                [at(Dir::West, true), at(Dir::East, false)]
            })
            .collect()
    }

    fn tank_at(x: i32, fluid: &'static str) -> impl Fn(Pos, Dir) -> Option<String> {
        move |pos, face| (pos == [x, 0, 0] && face == Dir::West).then(|| fluid.to_owned())
    }

    fn all(_: Pos, _: &str) -> bool {
        true
    }

    #[test]
    fn fluid_goes_from_face_to_face_and_reaches_the_end() {
        let reaches = line(1, 256.0);
        let mut flows = Flows::default();
        // At full speed a face takes a tick.
        assert_eq!(flows.step(&reaches, tank_at(-1, WATER), all), [([-1, 0, 0], Dir::West)]);
        assert!(flows.get([-1, 0, 0], Dir::East).is_none());
        assert_eq!(flows.step(&reaches, tank_at(-1, WATER), all), [([-1, 0, 0], Dir::East)]);
        for _ in 0..4 {
            assert_eq!(flows.step(&reaches, tank_at(-1, WATER), all).len(), 1);
        }
        assert!(flows.get([1, 0, 0], Dir::East).is_some_and(|f| f.complete() && !f.inbound));
        assert!(flows.step(&reaches, tank_at(-1, WATER), all).is_empty());
    }

    #[test]
    fn a_slow_pump_fills_a_face_over_many_ticks() {
        let reaches = line(0, 4.0);
        let mut flows = Flows::default();
        for _ in 0..15 {
            flows.step(&reaches, tank_at(0, WATER), all);
        }
        assert!(!flows.get([0, 0, 0], Dir::West).unwrap().complete());
        flows.step(&reaches, tank_at(0, WATER), all);
        flows.step(&reaches, tank_at(0, WATER), all);
        assert!(flows.get([0, 0, 0], Dir::West).unwrap().complete());
    }

    #[test]
    fn an_emptied_tank_lets_the_pipes_run_dry_from_its_side() {
        let reaches = line(1, 256.0);
        let mut flows = Flows::default();
        flows.settle(&reaches, tank_at(-1, WATER), all);
        assert_eq!(flows.0.len(), reaches.len());
        assert_eq!(flows.step(&reaches, |_, _| None, all), [([-1, 0, 0], Dir::West)]);
        assert_eq!(flows.step(&reaches, |_, _| None, all), [([-1, 0, 0], Dir::East)]);
        assert!(flows.get([1, 0, 0], Dir::East).is_some());
    }

    #[test]
    fn another_fluid_takes_the_place_of_the_first() {
        let reaches = line(0, 256.0);
        let mut flows = Flows::default();
        flows.settle(&reaches, tank_at(0, WATER), all);
        flows.step(&reaches, tank_at(0, "minecraft:lava"), all);
        flows.step(&reaches, tank_at(0, "minecraft:lava"), all);
        assert_eq!(flows.get([0, 0, 0], Dir::West).unwrap().fluid, "minecraft:lava");
    }

    #[test]
    fn a_filter_and_a_lost_pressure_stop_it() {
        let reaches = line(1, 256.0);
        let mut flows = Flows::default();
        flows.settle(&reaches, tank_at(-1, WATER), |pos, _| pos != [1, 0, 0]);
        assert!(flows.get([0, 0, 0], Dir::East).is_some());
        assert!(flows.get([1, 0, 0], Dir::West).is_none());
        assert_eq!(flows.step(&[], tank_at(-1, WATER), all).len(), 4);
        assert_eq!(flows, Flows::default());
    }

    #[test]
    fn a_reversed_pump_turns_the_whole_flows_round() {
        let reaches = line(0, 256.0);
        let mut flows = Flows::default();
        flows.settle(&reaches, tank_at(0, WATER), all);
        let back: Vec<Reach> = reaches.iter().map(|r| Reach { inbound: !r.inbound, ..*r }).collect();
        flows.step(&back, |pos, face| tank_at(0, WATER)(pos, face.opposite()), all);
        assert!(flows.get([0, 0, 0], Dir::East).unwrap().inbound);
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
