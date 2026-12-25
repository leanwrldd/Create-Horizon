//! `ClientMotionPacket`: the client tells the server its player stands on a moving structure.
//!
//! The client moves its own player and reports the move before `ContraptionCollider` runs (Create's order too: the
//! collider runs at the end of the level tick, `LocalPlayer.sendPosition` inside it). The server knows no structure
//! under a player, so what it hears is a player in the air. Create's packet handler puts that right on the server's
//! player (`setOnGround`, `causeFallDamage`, `fallDistance = 0`). Horizon's mod API can't set a server player's ground
//! flag, but it can edit a movement report before the server reads it, so here the message is remembered and the
//! next reports get their ground flag from it ([`Standing::correct`]): the server's own code then lands the player,
//! with the damage of a real fall and none while riding.

/// Bit 0 of a movement report's flags: `onGround`.
const ON_GROUND: u8 = 1;
/// Room for rounding in "the player hasn't risen by itself".
const RISE: f64 = 1.0E-3;
/// Ticks a message holds. The client sends one each tick it stands; this only ends the state of one that went quiet.
pub const HOLD: i64 = 20;
/// How far outside a structure's bounds a player who says it stands on one may be, in blocks: the report is a tick
/// old, and the server's structure and the client's are up to a few ticks apart.
pub const REACH: f64 = 3.0;

/// What the client says at the end of its player's tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClientMotion {
    /// It stands on a structure, and its own motion takes it no higher than `ceiling` (world Y) next tick. Higher
    /// than that is a jump.
    Standing { ceiling: f64 },
    /// It no longer does.
    Left,
}

impl ClientMotion {
    /// Standing at height `y` with vertical motion `motion_y`.
    pub fn standing(y: f64, motion_y: f64) -> Self {
        ClientMotion::Standing { ceiling: y + motion_y.max(0.0) + RISE }
    }

    pub fn encode(self) -> Vec<u8> {
        match self {
            ClientMotion::Standing { ceiling } => {
                let mut out = vec![1];
                out.extend_from_slice(&ceiling.to_be_bytes());
                out
            }
            ClientMotion::Left => vec![0],
        }
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        match data {
            [0] => Some(ClientMotion::Left),
            [1, rest @ ..] => {
                let ceiling = f64::from_be_bytes(rest.try_into().ok()?);
                ceiling.is_finite().then_some(ClientMotion::Standing { ceiling })
            }
            _ => None,
        }
    }
}

/// A player the server was told stands on a structure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub ceiling: f64,
    /// The game time it was said at.
    pub since: i64,
}

impl Standing {
    pub fn holds(&self, now: i64) -> bool {
        (0..=HOLD).contains(&(now - self.since))
    }

    /// Sets the ground flag of a movement report (`ServerboundMovePlayerPacket`; `packet` is its id's path, `body` the
    /// bytes after the id) unless it rises above the ceiling. Whether `body` changed.
    pub fn correct(&self, packet: &str, body: &mut [u8]) -> bool {
        // x, y, z as doubles, yaw and pitch as floats, then the flags.
        let (len, has_position) = match packet {
            "move_player_pos" => (25, true),
            "move_player_pos_rot" => (33, true),
            "move_player_rot" => (9, false),
            "move_player_status_only" => (1, false),
            _ => return false,
        };
        if body.len() != len || body[len - 1] & ON_GROUND != 0 {
            return false;
        }
        if has_position {
            let mut y = [0; 8];
            y.copy_from_slice(&body[8..16]);
            // Not a number is not on the ground either.
            if !(f64::from_be_bytes(y) <= self.ceiling) {
                return false;
            }
        }
        body[len - 1] |= ON_GROUND;
        true
    }
}

/// The vertical speed a player who stands on a structure goes on with, when it isn't the one it has. `left` is what the
/// collider left it at the end of its last tick, `now` what it has as the next begins. A fall that hurts makes the server
/// send the player a velocity, and in single player that is still the fall's: a floor of blocks stops it, but a structure
/// is none, and the player would go a block into it. Nothing else pulls a standing player down between two ticks.
pub fn kept_footing(left: f64, now: f64) -> Option<f64> {
    (now < left - RISE).then_some(left)
}

/// The fall the client's own copy of the player counts while it rides. The game adds each tick's drop onto the
/// structure to `fallDistance` and a client mod can't reset it (Create sets it to 0), so the first real landing after a
/// ride would sound like a long fall. This follows the same count to know how much of it was no fall.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RiddenFall {
    counted: f64,
    ridden: f64,
}

impl RiddenFall {
    /// One tick: the player's own move went `dy` up (down is negative), ended on a real block (`landed`) or on a
    /// structure (`standing`).
    pub fn tick(&mut self, dy: f64, landed: bool, standing: bool) {
        if landed {
            *self = Self::default();
            return;
        }
        self.counted += (-dy).max(0.0);
        if standing {
            self.ridden = self.counted;
        }
    }

    /// The part of a landing's `distance` that was a fall.
    pub fn fallen(&self, distance: f64) -> f64 {
        (distance - self.ridden).max(0.0)
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(y: f64, rotation: bool, flags: u8) -> Vec<u8> {
        let mut body = Vec::new();
        for v in [0.5, y, 0.5] {
            body.extend_from_slice(&f64::to_be_bytes(v));
        }
        if rotation {
            body.extend_from_slice(&[0; 8]);
        }
        body.push(flags);
        body
    }

    fn standing(y: f64, motion_y: f64) -> Standing {
        let ClientMotion::Standing { ceiling } = ClientMotion::standing(y, motion_y) else { unreachable!() };
        Standing { ceiling, since: 100 }
    }

    #[test]
    fn a_landing_that_hurts_does_not_push_the_player_into_the_structure() {
        assert_eq!(kept_footing(0.0, -0.97), Some(0.0));
        // A lift on its way down.
        assert_eq!(kept_footing(-0.25, -1.1), Some(-0.25));
        // Untouched, or thrown up by a hit.
        assert_eq!(kept_footing(-0.25, -0.25), None);
        assert_eq!(kept_footing(0.0, 0.4), None);
    }

    #[test]
    fn a_message_comes_back_as_it_went() {
        for message in [ClientMotion::Left, ClientMotion::standing(200.25, 0.1)] {
            assert_eq!(ClientMotion::decode(&message.encode()), Some(message));
        }
        assert_eq!(ClientMotion::decode(&[]), None);
        assert_eq!(ClientMotion::decode(&[1, 2, 3]), None);
        let mut nan = vec![1];
        nan.extend_from_slice(&f64::NAN.to_be_bytes());
        assert_eq!(ClientMotion::decode(&nan), None);
    }

    #[test]
    fn a_rider_drawn_down_by_gravity_is_reported_on_the_ground() {
        let s = standing(200.0, 0.0);
        let mut body = report(199.9216, false, 0);
        assert!(s.correct("move_player_pos", &mut body));
        assert_eq!(body, report(199.9216, false, 1));
        // The other flag (a horizontal collision) stays.
        let mut body = report(200.0, true, 2);
        assert!(s.correct("move_player_pos_rot", &mut body));
        assert_eq!(body, report(200.0, true, 3));
    }

    #[test]
    fn a_jump_off_the_structure_stays_a_jump() {
        let mut body = report(200.42, false, 0);
        assert!(!standing(200.0, 0.0).correct("move_player_pos", &mut body));
        assert_eq!(body, report(200.42, false, 0));
        // A lift going up carries its rider by its own speed: no jump.
        assert!(standing(200.0, 0.25).correct("move_player_pos", &mut report(200.25, false, 0)));
        assert!(!standing(200.0, 0.25).correct("move_player_pos", &mut report(200.42, false, 0)));
        assert!(!standing(200.0, 0.0).correct("move_player_pos", &mut report(f64::NAN, false, 0)));
    }

    #[test]
    fn a_report_with_no_position_is_corrected_and_other_packets_are_not() {
        let s = standing(200.0, 0.0);
        let mut turn = [0; 9];
        assert!(s.correct("move_player_rot", &mut turn));
        assert_eq!(turn[8], 1);
        let mut status = [0];
        assert!(s.correct("move_player_status_only", &mut status));
        assert_eq!(status, [1]);
        assert!(!s.correct("move_player_status_only", &mut status), "already on the ground");
        assert!(!s.correct("swing", &mut [0]));
        assert!(!s.correct("move_player_pos", &mut [0; 4]), "not that packet's length");
    }

    #[test]
    fn a_client_that_went_quiet_is_forgotten() {
        let s = standing(200.0, 0.0);
        assert!(s.holds(100) && s.holds(100 + HOLD));
        assert!(!s.holds(101 + HOLD));
        assert!(!s.holds(99), "the clock was set back");
    }

    #[test]
    fn a_ride_is_no_fall_and_the_drop_after_it_is() {
        let mut fall = RiddenFall::default();
        for _ in 0..100 {
            fall.tick(-0.0784, false, true);
        }
        // The game has counted 7.84 blocks; stepping onto a block is no fall.
        assert!(fall.fallen(7.84) < 1e-9);
        // Falling five blocks off it is five.
        for _ in 0..5 {
            fall.tick(-1.0, false, false);
        }
        assert!((fall.fallen(12.84) - 5.0).abs() < 1e-9);
        fall.tick(-0.1, true, false);
        assert!(fall.is_empty());
        assert_eq!(fall.fallen(3.0), 3.0);
    }
}
