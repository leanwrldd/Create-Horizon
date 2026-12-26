//! What a train does to those it hits (`ContraptionCollider.handleDamageFromTrain`), without game types. The collider
//! (`collider.rs`) asks for everything on the ground that a carriage touches and doesn't carry.
//!
//! `CServer.trainsCauseDamage` is always its default, true.

use super::actor::Vec3;
use super::collider_obb::{vadd, vlength, vmul, vnormalize, vscale, vsub};

/// The damage type.
pub const DAMAGE: &str = "create:run_over";
/// `SoundEvents.PLAYER_ATTACK_CRIT`, with its volume and pitch.
pub const SOUND: (&str, f32, f32) = ("minecraft:entity.player.attack.crit", 1.0, 0.75);
/// Blocks a tick: slower than this against the entity, or on the whole, the train only pushes.
const HARMLESS: f64 = 0.35f32 as f64;
/// The longest motion a hit leaves (`VecHelper.clamp`).
const FASTEST: f64 = 3.0;
/// The most a client can say its player was hurt: twice the speed limit of a hit's own motion.
const MOST: i32 = 160;

/// Whom the train hits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Victim {
    /// `MobCategory.MONSTER`: hurt twice as much.
    pub monster: bool,
    /// A player in creative or spectator mode: not hurt, nor thrown.
    pub spared: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub damage: i32,
    /// The entity's motion from here on: thrown ahead and up.
    pub motion: Vec3,
}

/// `train` is the carriage's motion, `entity` the entity's own (`getDeltaMovement`), `resolved` what the collision has
/// left of it.
pub fn hit(victim: Victim, train: Vec3, entity: Vec3, resolved: Vec3) -> Option<Hit> {
    let against = vsub(train, entity);
    if vlength(against) <= HARMLESS || vlength(train) <= HARMLESS || victim.spared {
        return None;
    }
    let damage = vlength(against) * if victim.monster { 2.0 } else { 1.0 };
    let ahead = vadd(vnormalize(vmul(train, [1.0, 0.0, 1.0])), [0.0, 0.25, 0.0]);
    let thrown = vadd(vadd(resolved, vscale(ahead, damage * 4.0)), against);
    let motion = if vlength(thrown) > FASTEST { vscale(vnormalize(thrown), FASTEST) } else { thrown };
    Some(Hit { damage: (damage * 16.0) as i32, motion })
}

/// `TrainCollisionPacket`: a client says its player was hit, and how hard.
pub fn encode(damage: i32) -> Vec<u8> {
    damage.to_be_bytes().to_vec()
}

pub fn decode(data: &[u8]) -> Option<i32> {
    let damage = i32::from_be_bytes(data.try_into().ok()?);
    (1..=MOST).contains(&damage).then_some(damage)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COW: Victim = Victim { monster: false, spared: false };

    #[test]
    fn a_slow_train_only_pushes() {
        assert_eq!(hit(COW, [0.3, 0.0, 0.0], [0.0; 3], [0.0; 3]), None);
        // Running along with it.
        assert_eq!(hit(COW, [0.6, 0.0, 0.0], [0.4, 0.0, 0.0], [0.0; 3]), None);
        // Running into a slow one.
        assert_eq!(hit(COW, [0.3, 0.0, 0.0], [-0.3, 0.0, 0.0], [0.0; 3]), None);
    }

    #[test]
    fn a_fast_one_hurts_and_throws() {
        let struck = hit(COW, [0.5, 0.0, 0.0], [0.0; 3], [0.0; 3]).unwrap();
        assert_eq!(struck.damage, 8);
        assert!((struck.motion[0] - 2.5).abs() < 1e-9 && (struck.motion[1] - 0.5).abs() < 1e-9, "{struck:?}");
        let monster = hit(Victim { monster: true, spared: false }, [0.5, 0.0, 0.0], [0.0; 3], [0.0; 3]).unwrap();
        assert_eq!(monster.damage, 16);
        assert!((vlength(monster.motion) - 3.0).abs() < 1e-9);
        assert_eq!(hit(Victim { monster: false, spared: true }, [0.9, 0.0, 0.0], [0.0; 3], [0.0; 3]), None);
    }

    #[test]
    fn a_client_says_only_what_can_be() {
        assert_eq!(decode(&encode(19)), Some(19));
        assert_eq!(decode(&encode(-4)), None);
        assert_eq!(decode(&encode(100_000)), None);
        assert_eq!(decode(&[1]), None);
    }
}
