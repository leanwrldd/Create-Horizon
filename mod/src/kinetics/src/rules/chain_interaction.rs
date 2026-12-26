//! Reaching for the chains between Chain Conveyors (`ChainConveyorShape`, `ChainConveyorInteractionHandler`,
//! `ChainPackageInteractionHandler`, `ChainConveyorRidingHandler`): which chain or wheel a look meets and where, what a click
//! there does, and hanging from a chain by a Wrench. No game types: the glue is `machines/chain_interaction.rs`.

use std::collections::BTreeSet;

use super::chain_conveyor::{
    self as chain, connection_stats, loop_threshold_crossed, rotate_y, shortest_angle_diff, wrap_angle, Stats,
};
use crate::Pos;

type Vec3 = [f64; 3];

/// Client to server: [`Click::encode`].
pub const CLICK_CHANNEL: &str = "create_rs:chain_click";
/// Client to server: whether the player hangs from a chain, every [`HANGING_EVERY`] ticks and when it lets go.
pub const RIDING_CHANNEL: &str = "create_rs:chain_riding";
/// Server to clients: who hangs from a chain (`ClientboundChainConveyorRidingPacket`).
pub const HANGING_CHANNEL: &str = "create_rs:chain_hanging";
pub const HANGING_EVERY: i64 = 10;
/// `ServerChainConveyorHandler`: how long the server believes it.
pub const HANGING_FOR: i64 = 20;

/// Half as thick as a chain is to the pointer.
const CHAIN_RADIUS: f64 = 0.175;

fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn scale(a: Vec3, by: f64) -> Vec3 {
    a.map(|v| v * by)
}
fn length(a: Vec3) -> f64 {
    a.iter().map(|v| v * v).sum::<f64>().sqrt()
}
fn corner(pos: Pos) -> Vec3 {
    pos.map(f64::from)
}

/// `AABB.clip`: where the line from `from` to `to` enters the box.
pub fn clip(low: Vec3, high: Vec3, from: Vec3, to: Vec3) -> Option<Vec3> {
    let along = sub(to, from);
    let (mut enter, mut leave) = (0.0f64, 1.0f64);
    for i in 0..3 {
        if along[i].abs() < 1.0e-9 {
            if from[i] < low[i] || from[i] > high[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((low[i] - from[i]) / along[i], (high[i] - from[i]) / along[i]);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    (enter <= leave && enter > 0.0).then(|| add(from, scale(along, enter)))
}

/// A conveyor as the client knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Conveyor {
    pub pos: Pos,
    pub connections: BTreeSet<Pos>,
    /// Its speed in rpm.
    pub rpm: f32,
}

impl Conveyor {
    fn stats(&self, connection: Pos) -> Stats {
        connection_stats(connection, self.rpm < 0.0)
    }
}

// ---- the shapes ---------------------------------------------------------------------------------------------------

/// `ChainConveyorOBB`: a chain as a box along z, stood at its start.
#[derive(Clone, Copy, Debug)]
struct Chain {
    connection: Pos,
    start: Vec3,
    long: f64,
    yaw: f64,
    pitch: f64,
}

impl Chain {
    fn new(connection: Pos, stats: &Stats) -> Self {
        let diff = sub(stats.end, stats.start);
        let flat = (diff[0] * diff[0] + diff[2] * diff[2]).sqrt();
        Chain { connection, start: stats.start, long: length(diff), yaw: diff[0].atan2(diff[2]), pitch: (-diff[1]).atan2(flat) }
    }

    fn out_of(&self, v: Vec3) -> Vec3 {
        let (sin, cos) = self.pitch.sin_cos();
        let v = [v[0], v[1] * cos - v[2] * sin, v[1] * sin + v[2] * cos];
        add(rotate_y(v, self.yaw.to_degrees()), self.start)
    }

    fn within(&self, v: Vec3) -> Vec3 {
        let v = rotate_y(sub(v, self.start), -self.yaw.to_degrees());
        let (sin, cos) = (-self.pitch).sin_cos();
        [v[0], v[1] * cos - v[2] * sin, v[1] * sin + v[2] * cos]
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        ([-CHAIN_RADIUS, -CHAIN_RADIUS, 0.0], [CHAIN_RADIUS, CHAIN_RADIUS, self.long])
    }

    /// `getChainPosition`: the nearest of the places a block apart along it.
    fn position(&self, met: Vec3) -> f32 {
        let dots = (length(corner(self.connection)) - 3.0).round();
        let margin = self.long - dots;
        let along = self.long.min(length(sub(met, self.start))) - margin;
        // `Mth.clamp`: a short chain's upper end can be under its lower one.
        let along = if along < 0.0 { 0.0 } else { along.min(self.long - margin * 2.0) };
        (along.round() + margin + 0.025) as f32
    }
}

/// `ChainConveyorBB`: the wheel.
const WHEEL: (Vec3, Vec3) = ([-0.5, 0.0, -0.5], [1.5, 0.5, 1.5]);

/// `getChainPosition` on the wheel: the nearest eighth of a turn.
fn wheel_position(met: Vec3) -> f32 {
    let angle = ((0.5 - met[0]).atan2(0.5 - met[2]).to_degrees() + 540.0) % 360.0;
    ((angle / 45.0).round() * 45.0) as f32
}

/// The place a look meets: on a chain, or on a wheel (no `connection`).
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    pub conveyor: Pos,
    pub connection: Option<Pos>,
    pub position: f32,
    /// Where that is in the world.
    pub at: Vec3,
}

/// `ChainConveyorInteractionHandler.clientTick`: the nearest chain or wheel between `from` and `to` that is no further than
/// `nearest` (squared: what the game's own pick found). `dismantling` looks through the wheels.
pub fn aim(conveyors: &[Conveyor], from: Vec3, to: Vec3, mut nearest: f64, dismantling: bool) -> Option<Aim> {
    let mut best = None;
    for conveyor in conveyors {
        let origin = corner(conveyor.pos);
        let (a, b) = (sub(from, origin), sub(to, origin));
        let mut meet = |met: Vec3, connection, position, at: Vec3| {
            let far = length(sub(met, a)).powi(2);
            if far <= nearest {
                nearest = far;
                best = Some(Aim { conveyor: conveyor.pos, connection, position, at: add(at, origin) });
            }
        };
        if !dismantling && let Some(met) = clip(WHEEL.0, WHEEL.1, a, b) {
            let position = wheel_position(met);
            let turned = rotate_y([0.0, 0.0, 0.875], f64::from(position));
            meet(met, None, position, add([0.5, 0.125, 0.5], turned));
        }
        for connection in &conveyor.connections {
            let shape = Chain::new(*connection, &conveyor.stats(*connection));
            let (low, high) = shape.bounds();
            if let Some(met) = clip(low, high, shape.within(a), shape.within(b)) {
                let met = shape.out_of(met);
                let position = shape.position(met);
                let at = shape.out_of([0.0, 0.0, f64::from(position).clamp(0.0, shape.long)]);
                meet(met, Some(*connection), position, at);
            }
        }
    }
    best
}

/// `AllShapes.CHAIN_CONVEYOR_INTERACTION` from above, in sixteenths: a quarter of the way round, the rest is the same turned.
const RING: [[i32; 2]; 5] = [[26, 0], [26, 16], [21, 16], [21, 21], [16, 21]];

/// The edges of that shape: the stepped ring, and the block's own ends above and below it.
fn wheel_edges() -> Vec<(Vec3, Vec3)> {
    let mut ring = Vec::new();
    for turn in 0..4 {
        for [mut x, mut z] in RING {
            for _ in 0..turn {
                (x, z) = (16 - z, x);
            }
            ring.push([x, z]);
        }
    }
    let caps = [[0, 0], [16, 0], [16, 16], [0, 16]];
    let mut out = Vec::new();
    let mut prism = |round: &[[i32; 2]], low: i32, high: i32, ends: &[i32]| {
        let at = |[x, z]: [i32; 2], y: i32| [x, y, z].map(|v| f64::from(v) / 16.0);
        for (i, corner) in round.iter().enumerate() {
            let next = round[(i + 1) % round.len()];
            out.extend(ends.iter().map(|y| (at(*corner, *y), at(next, *y))));
            out.push((at(*corner, low), at(*corner, high)));
        }
    };
    prism(&ring, 2, 14, &[2, 14]);
    prism(&caps, 0, 2, &[0]);
    prism(&caps, 14, 16, &[16]);
    out
}

/// `drawOutline`: the edges of what is aimed at.
pub fn outline(aim: &Aim, conveyor: &Conveyor) -> Vec<(Vec3, Vec3)> {
    let origin = corner(aim.conveyor);
    let Some(connection) = aim.connection else {
        return wheel_edges().into_iter().map(|(a, b)| (add(origin, a), add(origin, b))).collect();
    };
    let shape = Chain::new(connection, &conveyor.stats(connection));
    let (low, high) = shape.bounds();
    let point = |i: usize| add(origin, shape.out_of(std::array::from_fn(|axis| if i >> axis & 1 == 0 { low[axis] } else { high[axis] })));
    (0..8usize)
        .flat_map(|i| (0..3).filter(move |axis| i >> axis & 1 == 0).map(move |axis| (i, i | 1 << axis)))
        .map(|(a, b)| (point(a), point(b)))
        .collect()
}

// ---- clicks -------------------------------------------------------------------------------------------------------

/// What a click on a chain asks of the server (`ChainPackageInteractionPacket`, `ChainConveyorConnectionPacket`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    /// Takes the chain down.
    Dismantle { conveyor: Pos, connection: Pos },
    /// Hangs the package in hand on it.
    Put { conveyor: Pos, connection: Option<Pos>, position: f32 },
    /// Takes the package nearest to there off it.
    Take { conveyor: Pos, connection: Option<Pos>, position: f32 },
    /// The place for the Frogport in hand (`PackagePortTargetSelectionHandler.activePackageTarget`).
    Port { conveyor: Pos, connection: Option<Pos>, position: f32 },
}

impl Click {
    pub fn conveyor(&self) -> Pos {
        match *self {
            Click::Dismantle { conveyor, .. }
            | Click::Put { conveyor, .. }
            | Click::Take { conveyor, .. }
            | Click::Port { conveyor, .. } => conveyor,
        }
    }

    pub fn encode(&self) -> String {
        let place = |[x, y, z]: Pos| format!("{x} {y} {z}");
        let (what, conveyor, connection, position) = match *self {
            Click::Dismantle { conveyor, connection } => ("down", conveyor, Some(connection), 0.0),
            Click::Put { conveyor, connection, position } => ("put", conveyor, connection, position),
            Click::Take { conveyor, connection, position } => ("take", conveyor, connection, position),
            Click::Port { conveyor, connection, position } => ("port", conveyor, connection, position),
        };
        // No connection goes over as its own offset of nothing (`BlockPos.ZERO`).
        format!("{what} {} {} {position}", place(conveyor), place(connection.unwrap_or_default()))
    }

    pub fn decode(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split(' ').collect();
        let [what, x, y, z, cx, cy, cz, position] = words[..] else { return None };
        let place = |x: &str, y: &str, z: &str| Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?]);
        let conveyor = place(x, y, z)?;
        let connection = place(cx, cy, cz).filter(|c: &Pos| *c != [0; 3]);
        let position = position.parse::<f32>().ok().filter(|p| p.is_finite())?;
        Some(match what {
            "down" => Click::Dismantle { conveyor, connection: connection? },
            "put" => Click::Put { conveyor, connection, position },
            "take" => Click::Take { conveyor, connection, position },
            "port" => Click::Port { conveyor, connection, position },
            _ => return None,
        })
    }
}

/// `PackagePortTargetSelectionHandler.validateDiff`: why a Frogport at `port` can't work at `target` (a lang key and the text
/// without Create's file).
pub fn reaches(target: Vec3, port: Pos) -> Result<(), (&'static str, &'static str)> {
    let diff = sub(target, add(corner(port), [0.5, 0.0, 0.5]));
    if diff[1] < 0.0 {
        Err(("package_port.cannot_reach_down", "It can't work below itself"))
    } else if length(diff) > chain::PORT_RANGE {
        Err(("package_port.too_far", "Too far from the chain"))
    } else {
        Ok(())
    }
}

/// `applySettings` for a package taken: which of those on the wheel or the chain, by their positions, is nearest.
pub fn nearest_package(positions: impl Iterator<Item = f32>, connection: Option<Pos>, position: f32) -> Option<usize> {
    let off = |at: f32| if connection.is_none() { shortest_angle_diff(at, position).abs() } else { (at - position).abs() };
    positions.map(off).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).map(|(index, _)| index)
}

/// `ChainPackageInteractionHandler.onUse`: whether a look from `from` to `to` meets the package hanging at `at`.
pub fn meets_package(at: Vec3, from: Vec3, to: Vec3) -> bool {
    let (low, high) = (add(at, [-0.45, -0.7, -0.45]), add(at, [0.45, 0.7, 0.45]));
    clip(low, high, from, to).is_some()
}

// ---- riding -------------------------------------------------------------------------------------------------------

/// `ChainConveyorRidingHandler`: a player hanging from a chain or a wheel.
#[derive(Clone, Debug, PartialEq)]
pub struct Ride {
    pub conveyor: Pos,
    pub connection: Option<Pos>,
    pub position: f32,
    flipped: bool,
    catching_up: u32,
}

/// How the player is this tick.
#[derive(Clone, Copy, Debug)]
pub struct Rider {
    pub feet: Vec3,
    pub height: f64,
    /// `getScale`.
    pub scale: f64,
    pub motion: Vec3,
    pub look: Vec3,
}

impl Ride {
    /// `embark`.
    pub fn new(aim: &Aim, rpm: f32) -> Self {
        let Aim { conveyor, connection, position, .. } = *aim;
        Ride { conveyor, connection, position, flipped: rpm < 0.0, catching_up: 20 }
    }

    /// `clientTick`: the motion the player gets, or nothing when it lets go. `at` finds a conveyor.
    pub fn tick(&mut self, rider: &Rider, at: &dyn Fn(Pos) -> Option<Conveyor>) -> Option<Vec3> {
        let conveyor = at(self.conveyor)?;
        if self.connection.is_some_and(|connection| !conveyor.connections.contains(&connection)) {
            return None;
        }
        self.advance(&conveyor, rider.look, at);
        let conveyor = at(self.conveyor)?;
        let target = match self.connection {
            Some(connection) => chain::travel_position(&conveyor.stats(connection), self.position),
            None => add([0.5, 0.0, 0.5], rotate_y([0.0, 0.25, 1.0], f64::from(self.position))),
        };
        let hands = add(rider.feet, [0.0, rider.height + 0.5 * rider.scale, 0.0]);
        let diff = sub(add(target, corner(self.conveyor)), hands);
        self.catching_up = self.catching_up.saturating_sub(1);
        if self.catching_up == 0 && (length(diff) > 3.0 || diff[1] < -1.0) {
            return None;
        }
        Some(add(scale(rider.motion, 0.75), scale(diff, 0.25)))
    }

    /// `updateTargetPosition`.
    fn advance(&mut self, conveyor: &Conveyor, look: Vec3, at: &dyn Fn(Pos) -> Option<Conveyor>) {
        let speed = conveyor.rpm / 360.0;
        let reversed = conveyor.rpm < 0.0;
        if let Some(connection) = self.connection {
            let stats = conveyor.stats(connection);
            let other = std::array::from_fn(|i| self.conveyor[i] + connection[i]);
            if self.flipped != reversed {
                self.flipped = reversed;
                self.conveyor = other;
                self.position = stats.chain_length - self.position;
                self.connection = Some(connection.map(|v| -v));
                return;
            }
            self.position = stats.chain_length.min(self.position + speed.abs());
            if self.position >= stats.chain_length && at(other).is_some() {
                let sign = if reversed { -1.0 } else { 1.0 };
                self.position = wrap_angle(stats.tangent_angle + 180.0 + 2.0 * chain::OFF_BRANCH * sign);
                self.conveyor = other;
                self.connection = None;
            }
            return;
        }
        let before = self.position;
        self.position = wrap_angle(before + speed / (std::f32::consts::PI * chain::RADIUS) * 360.0);
        // The chain that goes most the way the player looks.
        let off = |connection: &Pos| {
            let way = corner(*connection);
            length(sub(scale(way, 1.0 / length(way)), look))
        };
        let Some(next) = conveyor.connections.iter().min_by(|a, b| off(a).total_cmp(&off(b))) else { return };
        if loop_threshold_crossed(self.position, before, conveyor.stats(*next).tangent_angle, reversed) {
            self.position = 0.0;
            self.connection = Some(*next);
        }
    }
}

/// A client's word that its player hangs from `conveyor`, or let go.
pub fn encode_riding([x, y, z]: Pos, stop: bool) -> String {
    format!("{x} {y} {z} {}", if stop { "off" } else { "on" })
}

pub fn decode_riding(text: &str) -> Option<(Pos, bool)> {
    let words: Vec<&str> = text.split(' ').collect();
    let [x, y, z, how] = words[..] else { return None };
    let stop = match how {
        "on" => false,
        "off" => true,
        _ => return None,
    };
    Some(([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?], stop))
}

pub fn encode_hanging(players: &[u128]) -> String {
    players.iter().map(|uuid| format!("{uuid:032x}")).collect::<Vec<_>>().join(" ")
}

pub fn decode_hanging(text: &str) -> Vec<u128> {
    text.split(' ').filter_map(|word| u128::from_str_radix(word, 16).ok()).collect()
}

// ---- the look of it -----------------------------------------------------------------------------------------------

/// A model part's place and turn: x, y, z in pixels, then the turns about x, y and z in radians.
pub type Part = [f32; 6];

/// `PlayerSkyhookRenderer.setHangingPose`: the head (as the game posed it), body, right and left arm, right and left leg (at
/// rest) of a player who hangs by the left hand or the right, `time` in ticks.
pub fn hanging_pose(parts: [Part; 6], left: bool, time: f32) -> [Part; 6] {
    const PI: f32 = std::f32::consts::PI;
    let [mut head, mut body, right_arm, left_arm, right_leg, left_leg] = parts;
    let sign = if left { -1.0 } else { 1.0 };
    let limb_swing = ((time * 0.3 / PI).sin() * 15.0).to_radians();
    let swing = sign * (15.0 + ((time + 10.0) * 0.3 / PI).sin() * 10.0).to_radians();
    let (sin, cos) = swing.sin_cos();
    let turned = |[x, y, ..]: Part| [x * cos - y * sin, x * sin + y * cos];
    head[0] = 0.0;
    head[5] = swing;
    body[5] = swing;
    let (mut hanging, mut other) = if left { (left_arm, right_arm) } else { (right_arm, left_arm) };
    let (mut leading, mut trailing) = if left { (left_leg, right_leg) } else { (right_leg, left_leg) };
    hanging[1] -= 3.0;
    let pivot = turned(hanging);
    let pivot = [pivot[0] + sign * 4.5, pivot[1] + 2.0];
    hanging[3] = -150f32.to_radians();
    hanging[5] = sign * 15f32.to_radians();
    [other[0], other[1]] = turned(other);
    other[5] = -sign * 20f32.to_radians() + 0.5 * swing + limb_swing;
    leading[1] -= 0.2;
    [leading[0], leading[1]] = turned(leading);
    leading[3] = -25f32.to_radians();
    leading[5] = sign * 10f32.to_radians() + 0.5 * swing + limb_swing;
    trailing[1] -= 0.8;
    [trailing[0], trailing[1]] = turned(trailing);
    trailing[3] = 10f32.to_radians();
    trailing[5] = -sign * 10f32.to_radians() + 0.5 * swing + limb_swing;
    for part in [&mut head, &mut body, &mut other, &mut leading, &mut trailing] {
        part[0] -= pivot[0];
        part[1] -= pivot[1];
    }
    if left {
        [head, body, other, hanging, trailing, leading]
    } else {
        [head, body, hanging, other, leading, trailing]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conveyor(pos: Pos, connections: &[Pos], rpm: f32) -> Conveyor {
        Conveyor { pos, connections: connections.iter().copied().collect(), rpm }
    }

    #[test]
    fn a_line_meets_a_box_where_it_enters() {
        let unit = ([0.0; 3], [1.0; 3]);
        assert_eq!(clip(unit.0, unit.1, [0.5, 0.5, -1.0], [0.5, 0.5, 3.0]), Some([0.5, 0.5, 0.0]));
        assert_eq!(clip(unit.0, unit.1, [2.0, 0.5, -1.0], [2.0, 0.5, 3.0]), None);
        assert_eq!(clip(unit.0, unit.1, [0.5, 0.5, -1.0], [0.5, 0.5, -0.5]), None);
        // From inside, nothing is entered.
        assert_eq!(clip(unit.0, unit.1, [0.5; 3], [0.5, 0.5, 3.0]), None);
    }

    #[test]
    fn a_look_at_a_chain_finds_the_place_on_it() {
        for link in [[10, 0, 0], [0, 6, 12], [-8, -4, 5]] {
            let from = conveyor([100, 60, -20], &[link], 16.0);
            let stats = from.stats(link);
            let middle = add(corner(from.pos), scale(add(stats.start, stats.end), 0.5));
            let eye = add(middle, [0.0, -2.0, 0.3]);
            let to = add(eye, scale(sub(middle, eye), 2.0));
            let met = aim(&[from.clone()], eye, to, f64::MAX, false).unwrap();
            assert_eq!((met.conveyor, met.connection), (from.pos, Some(link)));
            // The places are a block apart, and this one is on the chain.
            assert!(length(sub(met.at, middle)) < 0.75, "{met:?} {middle:?}");
            assert!((f64::from(met.position) - f64::from(stats.chain_length) / 2.0).abs() < 0.75);
            assert_eq!(outline(&met, &from).len(), 12);
            // Something nearer hides it.
            assert_eq!(aim(&[from], eye, to, 1.0, false), None);
        }
    }

    #[test]
    fn a_look_at_a_wheel_finds_an_eighth_of_a_turn() {
        let wheel = conveyor([0, 0, 0], &[], 16.0);
        let met = aim(&[wheel.clone()], [0.5, 0.25, 4.0], [0.5, 0.25, 0.0], f64::MAX, false).unwrap();
        assert_eq!((met.connection, met.position), (None, 0.0));
        assert!((met.at[2] - 1.375).abs() < 1e-9);
        let met = aim(&[wheel.clone()], [4.0, 0.25, 0.5], [0.0, 0.25, 0.5], f64::MAX, false).unwrap();
        assert_eq!(met.position, 90.0);
        // The ring's lines run along an axis each and close: every corner has as many ends.
        let edges = outline(&met, &wheel);
        assert_eq!(edges.len(), 20 * 3 + 4 * 2 * 2);
        for (a, b) in &edges {
            assert_eq!((0..3).filter(|i| (a[*i] - b[*i]).abs() > 1e-9).count(), 1, "{a:?} {b:?}");
        }
        assert_eq!(aim(&[wheel], [4.0, 0.25, 0.5], [0.0, 0.25, 0.5], f64::MAX, true), None);
    }

    #[test]
    fn a_click_comes_back_as_it_was() {
        for click in [
            Click::Dismantle { conveyor: [1, -2, 3], connection: [4, 0, -9] },
            Click::Put { conveyor: [1, -2, 3], connection: None, position: 45.0 },
            Click::Take { conveyor: [1, -2, 3], connection: Some([4, 0, -9]), position: 3.525 },
            Click::Port { conveyor: [1, -2, 3], connection: None, position: 180.0 },
        ] {
            assert_eq!(Click::decode(&click.encode()), Some(click));
        }
        assert_eq!(Click::decode("down 1 2 3 0 0 0 0"), None);
        assert_eq!(Click::decode("put 1 2 3 0 0 0 NaN"), None);
        assert_eq!(Click::decode("put 1 2 3"), None);
    }

    #[test]
    fn who_hangs_is_told() {
        assert_eq!(decode_riding(&encode_riding([1, -60, 3], true)), Some(([1, -60, 3], true)));
        assert_eq!(decode_riding("1 2 3 maybe"), None);
        let players = vec![7, u128::MAX];
        assert_eq!(decode_hanging(&encode_hanging(&players)), players);
        assert!(decode_hanging(&encode_hanging(&[])).is_empty());
    }

    #[test]
    fn a_port_reaches_up_and_five_blocks() {
        assert_eq!(reaches([0.5, 3.0, 0.5], [0, 0, 0]), Ok(()));
        assert_eq!(reaches([0.5, -0.1, 0.5], [0, 0, 0]).unwrap_err().0, "package_port.cannot_reach_down");
        assert_eq!(reaches([5.6, 0.0, 0.5], [0, 0, 0]).unwrap_err().0, "package_port.too_far");
    }

    #[test]
    fn a_hanging_player_is_the_mirror_image_with_the_other_hand() {
        let at = |x: f32, y: f32| [x, y, 0.0, 0.0, 0.0, 0.0];
        let rest = [at(0.0, 0.0), at(0.0, 0.0), at(-5.0, 2.0), at(5.0, 2.0), at(-1.9, 12.0), at(1.9, 12.0)];
        let right = hanging_pose(rest, false, 0.0);
        let left = hanging_pose(rest, true, 0.0);
        // The arm that holds on points up, and the other doesn't.
        assert!(right[2][3] < -2.6 && right[3][3] == 0.0 && left[3][3] < -2.6);
        assert_eq!(right[2][5], -left[3][5]);
        assert!((right[1][5] + left[1][5]).abs() < 1e-6 && (right[1][1] - left[1][1]).abs() < 1e-4);
        assert!((right[0][0] + left[0][0]).abs() < 1e-4);
    }

    #[test]
    fn the_nearest_package_is_taken() {
        let at = [350.0, 40.0, 100.0];
        assert_eq!(nearest_package(at.into_iter(), None, 5.0), Some(0));
        assert_eq!(nearest_package(at.into_iter(), Some([1, 0, 0]), 5.0), Some(1));
        assert_eq!(nearest_package(std::iter::empty(), None, 5.0), None);
    }

    /// Rides until it lets go or `ticks` are over: the conveyors it hung from in turn, and the last place of its hands.
    fn ride(conveyors: &[Conveyor], start: Ride, look: Vec3, ticks: usize) -> (Vec<Pos>, Option<Vec3>) {
        let find = |pos: Pos| conveyors.iter().find(|c| c.pos == pos).cloned();
        let mut ride = start;
        let mut rider = Rider { feet: [1.5, -2.0, 0.5], height: 1.8, scale: 1.0, motion: [0.0; 3], look };
        let mut seen = vec![ride.conveyor];
        for _ in 0..ticks {
            let Some(motion) = ride.tick(&rider, &find) else { return (seen, None) };
            rider.motion = motion;
            rider.feet = add(rider.feet, motion);
            if seen.last() != Some(&ride.conveyor) {
                seen.push(ride.conveyor);
            }
        }
        (seen, Some(add(rider.feet, [0.0, 2.3, 0.0])))
    }

    #[test]
    fn a_rider_goes_down_the_chain_and_on_the_way_they_look() {
        let (a, b, c) = ([0, 0, 0], [10, 0, 0], [10, 0, 10]);
        let conveyors = [
            conveyor(a, &[[10, 0, 0]], 128.0),
            conveyor(b, &[[-10, 0, 0], [0, 0, 10]], 128.0),
            conveyor(c, &[[0, 0, -10]], 128.0),
        ];
        let start = Ride { conveyor: a, connection: Some([10, 0, 0]), position: 0.0, flipped: false, catching_up: 20 };
        let (seen, _) = ride(&conveyors, start.clone(), [0.0, 0.0, 1.0], 80);
        assert_eq!(seen, vec![a, b, c]);
        // Looking back, it turns round at the wheel.
        let (seen, hands) = ride(&conveyors, start.clone(), [-1.0, 0.0, 0.0], 50);
        assert_eq!(seen, vec![a, b]);
        assert!(hands.is_some_and(|hands| hands[0] < 9.0), "{hands:?}");
        // A chain that is taken down lets go.
        let (_, hands) = ride(&[conveyor(a, &[], 128.0)], start, [1.0, 0.0, 0.0], 5);
        assert_eq!(hands, None);
    }

    #[test]
    fn a_reversed_network_carries_the_rider_back() {
        let (a, b) = ([0, 0, 0], [10, 0, 0]);
        let conveyors = |rpm| [conveyor(a, &[[10, 0, 0]], rpm), conveyor(b, &[[-10, 0, 0]], rpm)];
        let now = conveyors(-64.0);
        let find = |pos: Pos| now.iter().find(|c| c.pos == pos).cloned();
        let mut ride = Ride { conveyor: a, connection: Some([10, 0, 0]), position: 3.0, flipped: false, catching_up: 20 };
        let rider = Rider { feet: [3.0, -2.0, 0.5], height: 1.8, scale: 1.0, motion: [0.0; 3], look: [1.0, 0.0, 0.0] };
        ride.tick(&rider, &find).unwrap();
        assert_eq!((ride.conveyor, ride.connection), (b, Some([-10, 0, 0])));
    }
}
