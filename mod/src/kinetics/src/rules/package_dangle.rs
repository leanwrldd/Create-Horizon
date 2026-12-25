//! How a package swings under a chain: `ChainConveyorPackage.ChainConveyorPackagePhysicsData`,
//! `ChainConveyorBlockEntity.tickBoxVisuals` and the pose of `ChainConveyorRenderer.renderBox`. Only a client runs it;
//! the glue keeps one [`Dangle`] for each package, by the id the server gave it. No game types.

use super::chain_conveyor::{rotate_y, shortest_angle_diff};

/// `physicsDataCache`'s `ticksUntilExpired`: a package not drawn for this long is forgotten.
pub const EXPIRES: i64 = 30;
/// The most missed ticks that are caught up; the spring has settled by then.
const CATCH_UP: i64 = 20;

/// The spring a package hangs on. Positions are in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dangle {
    target: [f64; 3],
    prev_target: [f64; 3],
    pos: [f64; 3],
    prev_pos: [f64; 3],
    motion: [f64; 3],
    yaw: f32,
    prev_yaw: f32,
    /// The last tick it was moved.
    pub tick: i64,
}

/// What `renderBox` draws a package with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Where it hangs, in the world: 9/16 under the chain's point.
    pub at: [f64; 3],
    pub yaw: f32,
    pub z_rot: f32,
    pub x_rot: f32,
}

impl Dangle {
    /// A package first seen at `tick`, held by the chain at `held`.
    pub fn new(held: [f64; 3], yaw: f32, tick: i64) -> Self {
        let target = hung(held);
        Self { target, prev_target: target, pos: target, prev_pos: target, motion: [0.0; 3], yaw, prev_yaw: yaw, tick }
    }

    /// Brings it to `now`; `at(tick)` is where the chain holds the package at a tick, and its yaw.
    pub fn advance(&mut self, now: i64, at: impl Fn(i64) -> ([f64; 3], f32)) {
        if now < self.tick || now - self.tick > CATCH_UP {
            // Another world's time, or long out of sight.
            let (held, yaw) = at(now);
            *self = Self::new(held, yaw, now);
            return;
        }
        while self.tick < now {
            self.tick += 1;
            let (held, yaw) = at(self.tick);
            self.step(held, yaw);
        }
    }

    /// `tickBoxVisuals`.
    fn step(&mut self, held: [f64; 3], yaw: f32) {
        self.prev_target = self.target;
        self.prev_pos = self.pos;
        self.prev_yaw = self.yaw;
        let away = sub(self.pos, held);
        let distance = away.iter().map(|v| v * v).sum::<f64>().sqrt();
        if distance > 1.5 {
            self.pos = std::array::from_fn(|i| held[i] + away[i] / distance * 1.5);
        }
        let pull = sub(held, self.pos);
        let gravity = [0.0, -0.25, 0.0];
        self.motion = std::array::from_fn(|i| (self.motion[i] + gravity[i]) * 0.75 + pull[i] * 0.25);
        self.pos = std::array::from_fn(|i| self.pos[i] + self.motion[i]);
        self.target = hung(held);
        self.yaw += shortest_angle_diff(self.yaw, yaw) * 0.25;
    }

    /// `renderBox`'s pose, `partial` of the way from the last tick to the next.
    pub fn pose(&self, partial: f32) -> Pose {
        let t = f64::from(partial);
        let lerp = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
        let position = lerp(self.prev_pos, self.pos);
        let at = lerp(self.prev_target, self.target);
        let yaw = self.prev_yaw + shortest_angle_diff(self.prev_yaw, self.yaw) * partial;
        let down = rotate_y([at[0] - position[0], at[1] + 0.5 - position[1], at[2] - position[2]], f64::from(-yaw));
        let half = |side: f64| (side.atan2(down[1]).to_degrees() as f32 / 2.0).clamp(-25.0, 25.0);
        Pose { at, yaw, z_rot: half(-down[0]), x_rot: half(down[2]) }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

/// `targetPos`: 9/16 under the point the chain holds it at.
fn hung(held: [f64; 3]) -> [f64; 3] {
    [held[0], held[1] - 9.0 / 16.0, held[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_package_hangs_straight() {
        let held = [4.0, 70.0, -3.0];
        let mut dangle = Dangle::new(held, 30.0, 0);
        for now in 1..200 {
            dangle.advance(now, |_| (held, 30.0));
        }
        let pose = dangle.pose(0.5);
        assert_eq!(pose.at, [4.0, 70.0 - 9.0 / 16.0, -3.0]);
        assert!(pose.z_rot.abs() < 1e-3 && pose.x_rot.abs() < 1e-3, "{pose:?}");
        assert!((pose.yaw - 30.0).abs() < 1e-3);
    }

    #[test]
    fn a_moving_package_trails_behind() {
        // Along +x with no yaw: it tips about z, more the faster it goes, up to 25 degrees.
        let tip = |speed: f64| {
            let at = |t: i64| ([t as f64 * speed, 0.0, 0.0], 0.0);
            let mut dangle = Dangle::new(at(0).0, 0.0, 0);
            for now in 1..100 {
                dangle.advance(now, at);
            }
            let pose = dangle.pose(0.0);
            assert!(pose.x_rot.abs() < 1e-3);
            pose.z_rot
        };
        let (slow, fast) = (tip(0.05), tip(0.5));
        assert!(slow < 0.0 && fast < slow, "{slow} {fast}");
        assert!(tip(1.4) >= -25.0);
    }

    #[test]
    fn it_turns_the_short_way_and_starts_over_after_a_gap() {
        let mut dangle = Dangle::new([0.0; 3], 350.0, 10);
        dangle.advance(11, |_| ([0.0; 3], 10.0));
        assert!((dangle.pose(1.0).yaw - 355.0).abs() < 1e-3);
        dangle.advance(500, |_| ([9.0, 0.0, 0.0], 10.0));
        assert_eq!(dangle, Dangle::new([9.0, 0.0, 0.0], 10.0, 500));
        dangle.advance(3, |_| ([1.0, 0.0, 0.0], 0.0));
        assert_eq!(dangle.tick, 3);
    }
}
