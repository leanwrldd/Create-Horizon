//! What a Copycat takes from its material besides its look (`CopycatBlock`'s "Wrapped properties", `CopycatBlockEntity.setMaterial`).
//! The numbers of a block (hardness, light, sounds) are the game's to answer; what isn't one number is here. No game types.
//!
//! Known difference from Create: the crumbs of leaves have their plain colour, not the biome's.

use super::copycat::Material;
use super::copycat_particles::PARTICLES;
use crate::Pos;

/// `Iterate.directions`, the order `setMaterial` looks at the neighbours in.
pub const NEIGHBOURS: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// `CopycatBlockEntity.setMaterial`: a new kind of material lies the way the first neighbour lies that has it.
/// `neighbours`: the materials of the Copycats beside it in the same state, in [`NEIGHBOURS`] order.
pub fn joined(current: &Material, new: Material, neighbours: &[Material]) -> Material {
    if current.block == new.block {
        return new;
    }
    neighbours.iter().find(|other| other.block == new.block).cloned().unwrap_or(new)
}

/// The share of a fall's damage left by the material's own `fallOn` (`HayBlock`, `SlimeBlock`); a sneaking entity gets no
/// help from slime.
pub fn fall_share(material: &str, sneaking: bool) -> f32 {
    match material {
        "minecraft:hay_block" => 0.2,
        "minecraft:slime_block" if !sneaking => 0.0,
        _ => 1.0,
    }
}

/// What a tool does to a block: its hardness, and the tool's speed on it before anything else counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dig {
    pub hardness: f32,
    pub speed: f32,
}

/// `Player.getDestroySpeed`: Efficiency (`level * level + 1`) counts only where the tool is of use.
fn with_efficiency(speed: f32, efficiency: u32) -> f32 {
    if speed > 1.0 && efficiency > 0 { speed + (efficiency * efficiency + 1) as f32 } else { speed }
}

/// `getDestroyProgress` of the material, from the Copycat's own: haste, water, standing in the air and the harvest check
/// (which already asked the material) count the same for both, so only hardness and tool differ.
pub fn dig_progress(own_progress: f32, own: Dig, material: Dig, efficiency: u32) -> f32 {
    if material.hardness < 0.0 {
        return 0.0;
    }
    if material.hardness == 0.0 {
        return 1.0;
    }
    let speed = with_efficiency(material.speed, efficiency) / with_efficiency(own.speed, efficiency);
    own_progress * speed * own.hardness / material.hardness
}

/// `IBlockExtension.canEntityDestroy`: the tag of blocks the entity can't break.
pub fn immune_tag(entity: &str) -> Option<&'static str> {
    match entity {
        "minecraft:ender_dragon" => Some("minecraft:dragon_immune"),
        "minecraft:wither" | "minecraft:wither_skull" => Some("minecraft:wither_immune"),
        _ => None,
    }
}

/// The `particle` texture of the material, and its colour (`0xRRGGBB`) if it has one (`FoliageColor`'s defaults).
pub fn crumb(material: &str) -> Option<(&'static str, Option<u32>)> {
    let at = PARTICLES.binary_search_by(|(block, _)| (*block).cmp(material)).ok()?;
    let tint = match material {
        "minecraft:oak_leaves" | "minecraft:jungle_leaves" | "minecraft:acacia_leaves" | "minecraft:dark_oak_leaves" => Some(0x48_B5_18),
        "minecraft:spruce_leaves" => Some(0x61_99_61),
        "minecraft:birch_leaves" => Some(0x80_A7_55),
        "minecraft:mangrove_leaves" => Some(0x92_C6_48),
        _ => None,
    };
    Some((PARTICLES[at].1, tint))
}

#[cfg(test)]
mod tests {
    use super::super::copycat_facts as facts;
    use super::*;

    fn log(axis: &str) -> Material {
        Material { block: "minecraft:oak_log".into(), props: Vec::new() }.with("axis", axis)
    }

    #[test]
    fn a_new_material_lies_as_its_neighbour_does() {
        let beside = [Material::base(), log("x"), log("z")];
        assert_eq!(joined(&Material::base(), log("y"), &beside), log("x"));
        // Turning the same material is the player's own choice.
        assert_eq!(joined(&log("x"), log("y"), &beside), log("y"));
        assert_eq!(joined(&Material::base(), log("y"), &[]), log("y"));
    }

    #[test]
    fn hay_and_slime_soften_a_fall() {
        assert_eq!(fall_share("minecraft:hay_block", true), 0.2);
        assert_eq!(fall_share("minecraft:slime_block", false), 0.0);
        assert_eq!(fall_share("minecraft:slime_block", true), 1.0);
        assert_eq!(fall_share("minecraft:stone", false), 1.0);
    }

    #[test]
    fn digging_takes_the_materials_time() {
        let own = Dig { hardness: 3.0, speed: 6.0 };
        // Stone with the same pickaxe: twice as fast.
        assert_eq!(dig_progress(0.1, own, Dig { hardness: 1.5, speed: 6.0 }, 0), 0.2);
        // Dirt: the pickaxe is no use, and neither is its Efficiency.
        let dirt = dig_progress(0.1, own, Dig { hardness: 0.5, speed: 1.0 }, 0);
        assert!((dirt - 0.1).abs() < 1e-6);
        let dirt = dig_progress(0.1, own, Dig { hardness: 0.5, speed: 1.0 }, 2);
        assert!((dirt - 0.1 * 6.0 / 11.0).abs() < 1e-6);
        assert_eq!(dig_progress(0.1, own, Dig { hardness: -1.0, speed: 6.0 }, 0), 0.0);
        assert_eq!(dig_progress(0.0, own, Dig { hardness: 0.0, speed: 1.0 }, 0), 1.0);
    }

    #[test]
    fn every_material_has_a_crumb() {
        for block in facts::ACCEPTED.iter().chain(facts::TRAPDOORS).chain(facts::BARS) {
            assert!(crumb(block).is_some(), "{block}");
        }
        assert!(PARTICLES.is_sorted());
        assert_eq!(crumb("minecraft:stone"), Some(("block/stone", None)));
        assert_eq!(crumb("create:copycat_base"), None);
    }
}
