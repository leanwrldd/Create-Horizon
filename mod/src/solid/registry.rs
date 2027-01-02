//! The structures that are solid right now: one entry per running controller, per side.
//!
//! A controller reports its structure each tick it runs (`put`); the passes read the table
//! (`active`). The server and a client share a process in single player, so the two sides keep
//! their own entries.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use create_kinetics::rules::collider::{Rotation, StructurePose};
use create_kinetics::rules::solid::Solid;
use create_kinetics::rules::stabilized;
use create_kinetics::Pos;

use super::{STAY, Sample, Solids};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Server,
    Client,
}

/// A running structure.
#[derive(Clone)]
pub struct Entry {
    /// What the engine knows it by now (`contraption::saved_as`): its controller's block. A carriage's changes as it runs,
    /// the key it is kept under (`super::key_of`) doesn't.
    pub controller: Pos,
    pub solid: Arc<Solid>,
    /// `Contraption.anchor`.
    pub anchor: Pos,
    /// Where it was at `seen` (game time) and a tick before.
    pub sample: Sample,
    pub seen: i64,
    /// What `solid` was built from: a new one rebuilds it.
    pub token: u64,
    /// What hangs on it (`rules::stabilized`): each has an entry of its own beside this one, under its `part_key`, that
    /// comes and goes with this one.
    pub parts: Arc<[Part]>,
    /// Which of a structure's hanging parts this is; `None` for the structure itself.
    pub part: Option<usize>,
}

/// What hangs from the bearing at `bearing` of a structure.
#[derive(Clone)]
pub struct Part {
    pub bearing: Pos,
    pub solid: Arc<Solid>,
}

impl Entry {
    /// The entry of the structure's hanging part `index`, which goes with its bearing and doesn't turn.
    pub fn hanging(&self, index: usize, part: &Part) -> Entry {
        let (now, prev) = stabilized::slide(&self.pose(self.seen), part.bearing);
        Entry {
            solid: part.solid.clone(),
            sample: Sample::Slide { now, prev },
            parts: Arc::default(),
            part: Some(index),
            ..self.clone()
        }
    }

    /// The structure's pose at game time `now` (`StructurePose`). A structure no controller
    /// reported this tick has stood still since it did.
    pub fn pose(&self, now: i64) -> StructurePose {
        let stale = now > self.seen;
        match self.sample {
            Sample::Slide { now: at, prev } => {
                let prev = if stale { at } else { prev };
                StructurePose::translating(at, prev, [at[0] - prev[0], at[1] - prev[1], at[2] - prev[2]])
            }
            Sample::Turn { axis, now: angle, prev } => {
                let prev = if stale { angle } else { prev };
                StructurePose::turning(self.anchor.map(f64::from), axis, angle, prev)
            }
            Sample::Oriented { now: at, prev, initial_yaw, yaw, prev_yaw, pitch, prev_pitch } => {
                let (prev, prev_yaw, prev_pitch) = if stale { (at, yaw, pitch) } else { (prev, prev_yaw, prev_pitch) };
                StructurePose {
                    position: at,
                    prev_position: prev,
                    prev_pos_invalid: false,
                    delta_movement: [at[0] - prev[0], at[1] - prev[1], at[2] - prev[2]],
                    rotation: Rotation::Oriented { initial_yaw, pitch, yaw, prev_pitch, prev_yaw },
                    translating: false,
                }
            }
        }
    }
}

type Key = (Side, String, Pos);

static ENTRIES: LazyLock<Mutex<HashMap<Key, Entry>>> = LazyLock::new(Mutex::default);

/// The client's ticks, counted: its "now" for reports and passes. Not its game time: the server sets that now and then,
/// so two ticks can have the same one or it can go back, and what stood on a structure would be carried twice or not.
static CLIENT_TICK: AtomicI64 = AtomicI64::new(0);

fn table() -> MutexGuard<'static, HashMap<Key, Entry>> {
    ENTRIES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The token of the entry kept for a controller, if any, and what was built for it.
pub fn token(side: Side, dimension: &str, pos: Pos) -> Option<(u64, Solids)> {
    let solids = |e: &Entry| Solids { whole: e.solid.clone(), parts: e.parts.clone() };
    table().get(&(side, dimension.to_owned(), pos)).map(|e| (e.token, solids(e)))
}

/// Reports a structure, and with it what hangs on it.
pub fn put(side: Side, dimension: &str, pos: Pos, entry: Entry) {
    let mut table = table();
    for (i, part) in entry.parts.iter().enumerate() {
        table.insert((side, dimension.to_owned(), stabilized::part_key(pos, i)), entry.hanging(i, part));
    }
    table.insert((side, dimension.to_owned(), pos), entry);
}

/// A controller that no longer runs a structure (it was set down, or the block went away).
pub fn forget(side: Side, dimension: &str, pos: Pos) {
    take(side, dimension, pos);
}

/// A structure whose entity is gone: solid for [`FADE`] more ticks, for the word that it was set down can come after.
pub fn fade(side: Side, dimension: &str, pos: Pos, now: i64) {
    let mut table = table();
    let parts = table.get(&(side, dimension.to_owned(), pos)).map_or(0, |entry| entry.parts.len());
    for key in std::iter::once(pos).chain((0..parts).map(|i| stabilized::part_key(pos, i))) {
        if let Some(entry) = table.get_mut(&(side, dimension.to_owned(), key)) {
            entry.seen = entry.seen.min(now - (STAY - FADE));
        }
    }
}

/// Ticks a structure whose entity is gone stays.
const FADE: i64 = 3;

/// Takes a controller's entry out (a structure that was just set down), for the pose it was last in.
pub fn take(side: Side, dimension: &str, pos: Pos) -> Option<Entry> {
    let mut table = table();
    let entry = table.remove(&(side, dimension.to_owned(), pos))?;
    for i in 0..entry.parts.len() {
        table.remove(&(side, dimension.to_owned(), stabilized::part_key(pos, i)));
    }
    Some(entry)
}

/// The entry kept for a controller, if any.
pub fn get(side: Side, dimension: &str, pos: Pos) -> Option<Entry> {
    table().get(&(side, dimension.to_owned(), pos)).cloned()
}

/// The keys of the client's structures of `dimension` that nobody reported at `now`.
pub fn unreported(dimension: &str, now: i64) -> Vec<Pos> {
    table()
        .iter()
        .filter(|((side, d, _), entry)| *side == Side::Client && d == dimension && entry.seen < now)
        .map(|((_, _, pos), _)| *pos)
        .collect()
}

/// The client's tick, for [`Entry::seen`] on its side.
pub fn client_now() -> i64 {
    CLIENT_TICK.load(Ordering::Relaxed)
}

/// The client's tick is over.
pub fn client_tick_over() {
    CLIENT_TICK.fetch_add(1, Ordering::Relaxed);
}

/// The structures of a side and dimension that are still solid at `now`; the entries long gone are
/// dropped on the way.
pub fn active(side: Side, dimension: &str, now: i64) -> Vec<(Pos, Entry)> {
    let mut t = table();
    let mut out = Vec::new();
    t.retain(|(s, d, pos), entry| {
        if *s != side {
            return true;
        }
        let age = now - entry.seen;
        if age > 20 * STAY {
            return false;
        }
        if d == dimension && age <= STAY {
            out.push((*pos, entry.clone()));
        }
        true
    });
    out
}

/// Whether the client has any structure to collide with: one cheap check for the player's every tick.
pub fn client_any() -> bool {
    table().keys().any(|(side, ..)| *side == Side::Client)
}

#[cfg(test)]
mod tests {
    use super::*;
    use create_kinetics::Axis;
    use create_kinetics::rules::solid::Solid;

    fn entry(sample: Sample, seen: i64) -> Entry {
        Entry { controller: [0; 3], solid: Arc::new(Solid::build(&[], None)), anchor: [1, 2, 3], sample, seen, token: 0, parts: Arc::default(), part: None }
    }

    #[test]
    fn what_hangs_comes_and_goes_with_its_structure() {
        let part = Part { bearing: [5, 0, 0], solid: Arc::new(Solid::build(&[], None)) };
        let wheel = Entry { parts: Arc::from([part]), ..entry(Sample::Turn { axis: Axis::Z, now: 90.0, prev: 0.0 }, 5) };
        put(Side::Server, "test:hung", [9, 9, 9], wheel);
        let all = active(Side::Server, "test:hung", 5);
        assert_eq!(all.len(), 2);
        let (_, cabin) = all.iter().find(|(_, e)| e.part == Some(0)).expect("the cabin");
        // Its anchor cell would be at (1, 2, 3) + (-5, 5, 0) now, unturned.
        let pose = cabin.pose(5);
        assert!(pose.translating && (pose.position[0] + 4.0).abs() < 1e-5 && (pose.position[1] - 7.0).abs() < 1e-5);
        assert!(take(Side::Server, "test:hung", [9, 9, 9]).is_some());
        assert!(active(Side::Server, "test:hung", 5).is_empty());
    }

    #[test]
    fn a_slide_is_a_translating_pose_with_its_step() {
        let e = entry(Sample::Slide { now: [0.0, 1.1, 0.0], prev: [0.0, 1.0, 0.0] }, 10);
        let pose = e.pose(10);
        assert!(pose.translating);
        assert!((pose.delta_movement[1] - 0.1).abs() < 1e-12);
        assert_eq!(pose.prev_position, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn a_structure_nobody_reported_this_tick_stands_still() {
        let e = entry(Sample::Slide { now: [0.0, 1.1, 0.0], prev: [0.0, 1.0, 0.0] }, 10);
        let pose = e.pose(11);
        assert_eq!(pose.delta_movement, [0.0; 3]);
        assert_eq!(pose.prev_position, pose.position);
        let e = entry(Sample::Turn { axis: Axis::Y, now: 20.0, prev: 19.0 }, 10);
        let pose = e.pose(11);
        assert!(!pose.translating);
        assert_eq!(pose.position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn the_table_keeps_sides_apart_and_forgets() {
        let e = entry(Sample::Slide { now: [0.0; 3], prev: [0.0; 3] }, 5);
        put(Side::Server, "test:dim", [9, 9, 9], e.clone());
        put(Side::Client, "test:dim", [9, 9, 9], e);
        assert_eq!(active(Side::Server, "test:dim", 6).len(), 1);
        assert_eq!(active(Side::Server, "test:other", 6).len(), 0);
        assert_eq!(active(Side::Server, "test:dim", 6 + STAY + 1).len(), 0, "stale");
        forget(Side::Server, "test:dim", [9, 9, 9]);
        assert_eq!(active(Side::Server, "test:dim", 6).len(), 0);
        assert_eq!(active(Side::Client, "test:dim", 6).len(), 1);
        forget(Side::Client, "test:dim", [9, 9, 9]);
        forget(Side::Server, "test:dim", [9, 9, 9]);
        assert_eq!(active(Side::Client, "test:dim", 6).len(), 0);
    }
}
