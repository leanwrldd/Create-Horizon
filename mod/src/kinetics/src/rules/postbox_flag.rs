//! The flag of a Postbox (`PostboxBlockEntity.tick`, `PostboxRenderer.transformFlag`): it takes ten ticks to go up when the first
//! package comes in, the first two of them for the way up and the rest to wiggle, and ten to go down.

const SPEED: f32 = 0.1;
/// The flag falling past this rings.
const RING: f32 = 0.15;

/// `flag`: a value on its way from `from` at the tick `at` to one (`up`) or to none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flag {
    pub up: bool,
    pub from: f32,
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Up,
    Down,
}

impl Flag {
    /// The value `ticks` after the flag set off; kept as a difference, as a world's time is too long for a float.
    fn after(&self, ticks: f32) -> f32 {
        let way = SPEED * ticks.max(0.0);
        if self.up { (self.from + way).min(1.0) } else { (self.from - way).max(0.0) }
    }

    fn value(&self, now: i64) -> f32 {
        self.after((now - self.at) as f32)
    }

    /// One tick of a Postbox that holds packages or not: the flag's new way, if it takes one, and what is heard. A flag on its way
    /// up gets there first.
    pub fn tick(&self, full: bool, now: i64) -> (Option<Flag>, Option<Cue>) {
        let value = self.value(now);
        let turns = full != self.up && (!self.up || value >= 1.0);
        let new = turns.then_some(Flag { up: full, from: value, at: now });
        let falls = !self.up && value > RING && new.unwrap_or(*self).value(now + 1) <= RING;
        let cue = if turns && full { Some(Cue::Up) } else { falls.then_some(Cue::Down) };
        (new, cue)
    }

    /// Whether the flag stands still.
    pub fn rests(&self, now: i64) -> bool {
        self.value(now) == if self.up { 1.0 } else { 0.0 }
    }

    /// Degrees from hanging down, `partial` into the tick `now`.
    pub fn angle(&self, now: i64, partial: f32) -> f32 {
        let value = self.after((now - self.at) as f32 + partial);
        let mut progress = (value * 5.0).min(1.0).powi(2);
        if self.up && value < 1.0 && progress == 1.0 {
            let wiggle = (value - 0.2) / 0.8;
            progress += (wiggle * std::f32::consts::TAU * 4.0).sin() / 8.0 / (8.0 * wiggle).max(1.0);
        }
        progress * 90.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_up_in_two_ticks_and_wiggles_for_eight() {
        let (flag, cue) = Flag::default().tick(true, 1_000);
        let flag = flag.unwrap();
        assert_eq!((flag, cue), (Flag { up: true, from: 0.0, at: 1_000 }, Some(Cue::Up)));
        assert_eq!(flag.angle(1_000, 0.0), 0.0);
        assert!((flag.angle(1_001, 0.0) - 22.5).abs() < 1e-3);
        assert!((flag.angle(1_002, 0.0) - 90.0).abs() < 1e-3);
        assert!(flag.angle(1_002, 0.5) > 95.0);
        assert!(flag.angle(1_003, 0.5) < 90.0);
        assert!(!flag.rests(1_009));
        assert!(flag.rests(1_010));
        assert_eq!(flag.angle(1_010, 0.0), 90.0);
    }

    #[test]
    fn it_finishes_going_up_before_it_goes_down_and_rings_near_the_end() {
        let up = Flag { up: true, from: 0.0, at: 0 };
        assert_eq!(up.tick(false, 5), (None, None));
        let (down, cue) = up.tick(false, 12);
        let down = down.unwrap();
        assert_eq!((down.up, down.from, cue), (false, 1.0, None));
        let rings: Vec<i64> = (13..40).filter(|now| down.tick(false, *now).1 == Some(Cue::Down)).collect();
        assert_eq!(rings, [20]);
        assert!(down.rests(22));
    }

    #[test]
    fn a_falling_flag_turns_at_once() {
        let down = Flag { up: false, from: 1.0, at: 0 };
        let (up, cue) = down.tick(true, 5);
        let up = up.unwrap();
        assert!(up.up && (up.from - 0.5).abs() < 1e-5);
        assert_eq!(cue, Some(Cue::Up));
        assert!(up.rests(10));
    }

    #[test]
    fn a_full_box_with_its_flag_up_does_nothing() {
        let up = Flag { up: true, from: 0.0, at: 0 };
        assert_eq!(up.tick(true, 500), (None, None));
        assert_eq!(Flag::default().tick(false, 500), (None, None));
    }
}
