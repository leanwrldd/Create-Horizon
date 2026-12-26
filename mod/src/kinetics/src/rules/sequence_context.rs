//! How a turning instruction's target reaches the machines it drives, so that they stop exactly there
//! (`SequencedGearshiftBlockEntity.SequenceContext`, `KineticBlockEntity.copySequenceContextFrom`, `sequencedAngleLimit`,
//! `sequencedOffsetLimit`). A Sequenced Gearshift or a Valve Handle reports a [`Target`]; the network's solve gives every block
//! it drives an [`Aim`]: the same target, scaled by how fast that block turns beside it. A bearing, piston, pulley or gantry
//! keeps what is left of it beside its snapshot ([`Limit`]) and stands still once it is used up.
//!
//! Known difference from Create: a change of speed in the middle of an instruction leaves what is left to turn as it is, where
//! Create gives the machine the whole target again (scaled by the new speed).

use crate::rules::sequenced_gearshift::Op;

/// What a source tells the blocks it drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// `TurnAngle` or `TurnDistance` (`SequencerInstructions.needsPropagation`).
    pub op: Op,
    /// Degrees or blocks at the source's output.
    pub value: f32,
    /// The output's multiple of the source's own speed.
    pub modifier: f32,
    /// Different for each instruction run, so that two alike in a row are two.
    pub serial: i32,
}

/// What one driven block has to turn or move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub op: Op,
    pub serial: i32,
    /// Degrees or blocks at this block.
    pub amount: f32,
}

impl Target {
    /// `SequenceContext.getEffectiveValue`: the target for a block turning at `there` while the source turns at `source`.
    /// None when nothing turns.
    pub fn aim(&self, source: f32, there: f32) -> Option<Aim> {
        let output = source * self.modifier;
        if output == 0.0 || there == 0.0 {
            return None;
        }
        Some(Aim { op: self.op, serial: self.serial, amount: (self.value * there / output).abs() })
    }
}

/// What a machine keeps: the instruction it follows, and how far it may still go from its snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub serial: i32,
    pub left: f32,
}

/// The limit a machine follows from this tick on. `aim` is what the network says (already of the machine's kind), `rpm` its
/// speed. A machine that stands still keeps what it had: the network is empty for a few ticks after a load.
pub fn follow(had: Option<Limit>, aim: Option<Aim>, rpm: f32) -> Option<Limit> {
    match aim {
        Some(aim) if had.is_some_and(|had| had.serial == aim.serial) => had,
        Some(aim) => Some(Limit { serial: aim.serial, left: aim.amount }),
        None if rpm == 0.0 => had,
        None => None,
    }
}

/// The game time a machine that left its snapshot at `since` under `limit` has got to at `now`, moving `rate` a tick: `now`,
/// or the moment it arrived.
pub fn reached(limit: Option<Limit>, since: i64, rate: f32, now: f64) -> f64 {
    match limit {
        Some(limit) if rate != 0.0 => now.min(since as f64 + f64::from(limit.left.max(0.0)) / f64::from(rate.abs())),
        _ => now,
    }
}

/// The limit to keep with a snapshot taken at `now` of a machine whose last one was at `since`.
pub fn rest(limit: Option<Limit>, since: i64, rate: f32, now: i64) -> Option<Limit> {
    limit.map(|limit| Limit { left: left_at(limit.left, since, rate, now as f64), ..limit })
}

/// Whether the machine has gone as far as its instruction wants: it stands still though its shaft turns.
pub fn arrived(limit: Option<Limit>, since: i64, rate: f32, now: i64) -> bool {
    rest(limit, since, rate, now).is_some_and(|limit| limit.left == 0.0)
}

/// What is left at `now` of the `left` a machine had at `since`. Less than a ten thousandth is nothing: it has arrived.
fn left_at(left: f32, since: i64, rate: f32, now: f64) -> f32 {
    let left = f64::from(left) - (now - since as f64).max(0.0) * f64::from(rate.abs());
    if left < 1e-4 { 0.0 } else { left as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUARTER: Target = Target { op: Op::TurnAngle, value: 90.0, modifier: -2.0, serial: 7 };

    #[test]
    fn a_geared_down_machine_turns_its_share() {
        // The output turns at -32 for an input of 16; a machine behind a 2:1 gear at 16.
        assert_eq!(QUARTER.aim(16.0, 16.0).map(|a| a.amount), Some(45.0));
        assert_eq!(QUARTER.aim(16.0, -32.0).map(|a| a.amount), Some(90.0));
        // At any speed.
        assert_eq!(QUARTER.aim(64.0, -128.0).map(|a| a.amount), Some(90.0));
        assert_eq!(QUARTER.aim(0.0, 0.0), None);
    }

    #[test]
    fn each_instruction_is_followed_once() {
        let aim = QUARTER.aim(16.0, 32.0);
        let first = follow(None, aim, 32.0).unwrap();
        assert_eq!(first, Limit { serial: 7, left: 90.0 });
        // Part of the way there, the same instruction changes nothing.
        let on = Limit { left: 30.0, ..first };
        assert_eq!(follow(Some(on), aim, 32.0), Some(on));
        // The next one alike starts again.
        let next = Target { serial: 8, ..QUARTER }.aim(16.0, 32.0);
        assert_eq!(follow(Some(on), next, 32.0), Some(Limit { serial: 8, left: 90.0 }));
        // A load or a pause keeps it; plain rotation ends it.
        assert_eq!(follow(Some(on), None, 0.0), Some(on));
        assert_eq!(follow(Some(on), None, 32.0), None);
    }

    #[test]
    fn a_machine_stops_the_moment_it_arrives() {
        // 90 degrees at 4.8 a tick: 18.75 ticks.
        let limit = |left| Some(Limit { serial: 1, left });
        assert_eq!(reached(limit(90.0), 100, -4.8, 110.0), 110.0);
        assert!((reached(limit(90.0), 100, -4.8, 200.0) - 118.75).abs() < 1e-4);
        assert_eq!(reached(None, 100, 4.8, 200.0), 200.0);
        assert_eq!(reached(limit(0.0), 100, 4.8, 101.0), 100.0);
        assert!((left_at(90.0, 100, 4.8, 110.0) - 42.0).abs() < 1e-4);
        assert_eq!(left_at(90.0, 100, 4.8, 119.0), 0.0);
        assert!(arrived(limit(90.0), 100, 4.8, 119) && !arrived(limit(90.0), 100, 4.8, 118));
        // Held still, nothing is used up.
        assert_eq!(rest(limit(90.0), 100, 0.0, 400), limit(90.0));
    }
}
