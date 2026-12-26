//! The entities of a schematic (`SchematicPrinter`'s last stage, `ItemRequirement.of(Entity)`,
//! `SchematicAndQuillItem.clampGlueBoxes`, `StructureTemplate.placeEntities`): which of the world's entities a
//! schematic keeps, how each is turned with it, what a Schematicannon pays for one, and glue, which this mod keeps as
//! boxes ([`GlueBox`]) and a schematic file holds as Create's `create:super_glue` entity.
//!
//! Known differences from Create, for the README:
//! - A Schematic and Quill keeps item frames, armor stands, paintings and glue; Create's file holds every entity in the
//!   box (animals, dropped items), which its cannon never prints.
//! - A schematic both mirrored and turned faces its frames the way its blocks go (vanilla turns first, then mirrors).

use crate::Dir;
use crate::rules::schematic_nbt::Nbt;
use crate::rules::schematic_structure::{Entity, Pos};
use crate::rules::schematic_transform::{Mirror, Rotation, transform_dir, transform_pos};
use crate::rules::super_glue::{self, GlueBox};

/// `AllEntityTypes.SUPER_GLUE`'s id, and its item's.
pub const GLUE: &str = super_glue::ITEM;
const ITEM_FRAME: &str = "minecraft:item_frame";
const GLOW_ITEM_FRAME: &str = "minecraft:glow_item_frame";
const ARMOR_STAND: &str = "minecraft:armor_stand";
const PAINTING: &str = "minecraft:painting";

/// The slots an armor stand saves under `equipment`.
const EQUIPMENT: [&str; 6] = ["mainhand", "offhand", "feet", "legs", "chest", "head"];
/// The parts of an item `ComponentProcessors.withUnsafeComponentsDiscarded` leaves on it.
const SAFE: [&str; 4] =
    ["minecraft:damage", "minecraft:enchantments", "minecraft:potion_contents", "minecraft:stored_enchantments"];

/// One thing a shot takes (`ItemRequirement.StackRequirement`).
#[derive(Clone, Debug, PartialEq)]
pub enum Need {
    /// So many of an item, whatever is on it.
    Item(String, u32),
    /// One item exactly like this one (`StrictNbtStackRequirement`).
    Exact(Nbt),
    /// One use of an item (`ItemUseType.DAMAGE`).
    Use(String),
}

impl Need {
    pub fn item(&self) -> &str {
        match self {
            Need::Item(item, _) | Need::Use(item) => item,
            Need::Exact(stack) => stack.get("id").and_then(Nbt::as_str).unwrap_or_default(),
        }
    }
}

fn kind(nbt: &Nbt) -> &str {
    nbt.get("id").and_then(Nbt::as_str).unwrap_or_default()
}

fn is_frame(kind: &str) -> bool {
    matches!(kind, ITEM_FRAME | GLOW_ITEM_FRAME)
}

fn point(tag: Option<&Nbt>) -> Option<[f64; 3]> {
    let list = tag?.as_list()?;
    Some([list.first()?.as_f64()?, list.get(1)?.as_f64()?, list.get(2)?.as_f64()?])
}

fn block_of(at: [f64; 3]) -> Pos {
    at.map(|v| v.floor() as i32)
}

/// Only what `withUnsafeComponentsDiscarded` keeps of a stack.
fn safe_stack(stack: &Nbt) -> Nbt {
    let mut stack = stack.clone();
    if let Some(Nbt::Compound(mut parts)) = stack.remove("components") {
        parts.retain(|name, _| SAFE.contains(&name.as_str()));
        if !parts.is_empty() {
            stack.put("components", Nbt::Compound(parts));
        }
    }
    stack
}

fn holds_something(stack: &Nbt) -> bool {
    !matches!(kind(stack), "" | "minecraft:air")
}

// --- saving ---------------------------------------------------------------------------------------

/// `StructureTemplate.fillEntityList` for one entity of the world, saved as `nbt`: none for a kind a schematic doesn't
/// keep. `low` is the box's lower corner. A live entity's data doesn't name its `kind`; the file's does.
pub fn from_world(low: Pos, kind: &str, nbt: &Nbt) -> Option<Entity> {
    if !is_frame(kind) && !matches!(kind, ARMOR_STAND | PAINTING) {
        return None;
    }
    let at = point(nbt.get("Pos"))?;
    let pos = [0, 1, 2].map(|i| at[i] - f64::from(low[i]));
    let block_pos = match nbt.get("block_pos") {
        Some(Nbt::IntArray(v)) if v.len() == 3 => [0, 1, 2].map(|i| v[i] - low[i]),
        _ => block_of(pos),
    };
    let mut nbt = nbt.clone();
    nbt.remove("UUID");
    nbt.put("id", Nbt::string(kind));
    Some(Entity { pos, block_pos, nbt })
}

/// `clampGlueBoxes`: the part of each glue that lies in the box `size` from `low`, but for one that covers a single block.
pub fn glue_within(low: Pos, size: Pos, glue: &[GlueBox]) -> Vec<Entity> {
    let high = [0, 1, 2].map(|i| low[i] + size[i] - 1);
    glue.iter()
        .filter_map(|b| {
            let min = [0, 1, 2].map(|i| b.min[i].max(low[i]) - low[i]);
            let max = [0, 1, 2].map(|i| b.max[i].min(high[i]) - low[i]);
            ((0..3).all(|i| min[i] <= max[i]) && min != max).then(|| glue_entity(GlueBox { min, max }))
        })
        .collect()
}

/// `SuperGlueEntity.addAdditionalSaveData`: its box about where it stands, the middle of the box's floor.
fn glue_entity(b: GlueBox) -> Entity {
    let half = [0, 1, 2].map(|i| f64::from(b.max[i] - b.min[i] + 1) / 2.0);
    let pos = [f64::from(b.min[0]) + half[0], f64::from(b.min[1]), f64::from(b.min[2]) + half[2]];
    let mut nbt = Nbt::compound();
    nbt.put("id", Nbt::string(GLUE));
    nbt.put("From", Nbt::doubles(&[-half[0], 0.0, -half[2]]));
    nbt.put("To", Nbt::doubles(&[half[0], half[1] * 2.0, half[2]]));
    Entity { pos, block_pos: block_of(pos), nbt }
}

// --- laying out -----------------------------------------------------------------------------------

/// `StructureTemplate.transform(Vec3, mirror, rotation, pivot)` with the pivot at the origin.
fn transform_point(at: [f64; 3], mirror: Mirror, rotation: Rotation) -> [f64; 3] {
    let [mut x, y, mut z] = at;
    match mirror {
        Mirror::LeftRight => z = 1.0 - z,
        Mirror::FrontBack => x = 1.0 - x,
        Mirror::None => {}
    }
    match rotation {
        Rotation::Counterclockwise90 => [z, y, 1.0 - x],
        Rotation::Clockwise90 => [1.0 - z, y, x],
        Rotation::Clockwise180 => [1.0 - x, y, 1.0 - z],
        Rotation::None => [x, y, z],
    }
}

/// `Entity.mirror` then `Entity.rotate`: a yaw in degrees turned with the schematic.
fn transform_yaw(yaw: f64, mirror: Mirror, rotation: Rotation) -> f64 {
    let yaw = match mirror {
        Mirror::LeftRight => 180.0 - yaw,
        Mirror::FrontBack => -yaw,
        Mirror::None => yaw,
    };
    let turn = match rotation {
        Rotation::None => 0.0,
        Rotation::Clockwise90 => 90.0,
        Rotation::Clockwise180 => 180.0,
        Rotation::Counterclockwise90 => 270.0,
    };
    (yaw + turn).rem_euclid(360.0)
}

/// What a 1.21.1 file, Create's own, says an armor stand wears (`HandItems`, `ArmorItems`), as `equipment`.
fn equip(nbt: &mut Nbt) {
    for (old, slots) in [("HandItems", &EQUIPMENT[..2]), ("ArmorItems", &EQUIPMENT[2..])] {
        let Some(Nbt::List(stacks)) = nbt.remove(old) else { continue };
        let mut worn = nbt.remove("equipment").unwrap_or_else(Nbt::compound);
        for (slot, stack) in slots.iter().zip(stacks).filter(|(_, stack)| holds_something(stack)) {
            worn.put(slot, stack);
        }
        nbt.put("equipment", worn);
    }
}

/// The directions a painting's `facing` counts.
const FLAT: [Dir; 4] = [Dir::South, Dir::West, Dir::North, Dir::East];

/// The entity as `SchematicPrinter.loadSchematic` holds it: turned with the schematic, about its anchor, and with only
/// what is safe to copy on the items it holds (`SchematicLevel.addFreshEntity`).
pub fn laid_out(entity: &Entity, mirror: Mirror, rotation: Rotation) -> Entity {
    let mut nbt = entity.nbt.clone();
    let kind = kind(&nbt).to_owned();
    for key in ["UUID", "Pos", "block_pos", "TileX", "TileY", "TileZ", "Passengers", "leash"] {
        nbt.remove(key);
    }
    let direction = nbt.get("Facing").or_else(|| nbt.get("facing")).and_then(Nbt::as_int);
    if is_frame(&kind) {
        let facing = direction.and_then(|i| Dir::ALL.get(usize::try_from(i).ok()?)).copied().unwrap_or(Dir::Down);
        let facing = transform_dir(facing, mirror, rotation);
        let index = Dir::ALL.iter().position(|d| *d == facing).unwrap_or(0);
        nbt.remove("facing");
        nbt.put("Facing", Nbt::Byte(index as i8));
        if let Some(item) = nbt.remove("Item").filter(holds_something) {
            nbt.put("Item", safe_stack(&item));
        }
    } else if kind == PAINTING {
        let facing = direction.and_then(|i| FLAT.get(usize::try_from(i).ok()?)).copied().unwrap_or(Dir::South);
        let facing = transform_dir(facing, mirror, rotation);
        let index = FLAT.iter().position(|d| *d == facing).unwrap_or(0);
        nbt.remove("Facing");
        nbt.put("facing", Nbt::Byte(index as i8));
    } else if kind == GLUE {
        // `SuperGlueEntity.rotate`: a quarter turn swaps the box's sides; it stands in the middle of them.
        if matches!(rotation, Rotation::Clockwise90 | Rotation::Counterclockwise90) {
            for key in ["From", "To"] {
                if let Some([x, y, z]) = point(nbt.get(key)) {
                    nbt.put(key, Nbt::doubles(&[z, y, x]));
                }
            }
        }
    } else if let Some([yaw, pitch]) = nbt.get("Rotation").and_then(Nbt::as_list).and_then(|r| {
        Some([r.first()?.as_f64()?, r.get(1)?.as_f64()?])
    }) {
        let yaw = transform_yaw(yaw, mirror, rotation);
        nbt.put("Rotation", Nbt::List(vec![Nbt::Float(yaw as f32), Nbt::Float(pitch as f32)]));
    }
    equip(&mut nbt);
    if let Some(Nbt::Compound(worn)) = nbt.get("equipment").cloned() {
        let worn = worn.into_iter().map(|(slot, stack)| (slot, safe_stack(&stack))).collect();
        nbt.put("equipment", Nbt::Compound(worn));
    }
    Entity {
        pos: transform_point(entity.pos, mirror, rotation),
        block_pos: if is_frame(&kind) || kind == PAINTING {
            transform_pos(entity.block_pos, mirror, rotation)
        } else {
            block_of(transform_point(entity.pos, mirror, rotation))
        },
        nbt,
    }
}

// --- printing -------------------------------------------------------------------------------------

/// `ItemRequirement.of(entity)`: none for one a cannon can't print (`INVALID`).
pub fn needs(nbt: &Nbt) -> Option<Vec<Need>> {
    match kind(nbt) {
        frame if is_frame(frame) => {
            let mut needs = vec![Need::Item(frame.to_owned(), 1)];
            needs.extend(nbt.get("Item").filter(|item| holds_something(item)).map(one));
            Some(needs)
        }
        ARMOR_STAND => {
            let mut needs = vec![Need::Item(ARMOR_STAND.to_owned(), 1)];
            let worn = nbt.get("equipment");
            needs.extend(EQUIPMENT.iter().filter_map(|slot| worn?.get(slot)).filter(|item| holds_something(item)).map(one));
            Some(needs)
        }
        GLUE => Some(vec![Need::Use(GLUE.to_owned())]),
        _ => None,
    }
}

fn one(stack: &Nbt) -> Need {
    let mut stack = stack.clone();
    stack.put("count", Nbt::Int(1));
    Need::Exact(stack)
}

/// What a landed entity is made of: its data for a schematic whose anchor is at `anchor`, and where it stands.
pub fn landing(entity: &Entity, anchor: Pos) -> ([f64; 3], Nbt) {
    let mut nbt = entity.nbt.clone();
    let kind = kind(&nbt);
    if is_frame(kind) || kind == PAINTING {
        nbt.put("block_pos", Nbt::IntArray([0, 1, 2].map(|i| entity.block_pos[i] + anchor[i]).to_vec()));
    }
    ([0, 1, 2].map(|i| entity.pos[i] + f64::from(anchor[i])), nbt)
}

/// The glue a `create:super_glue` entity standing at `at` is, in whole blocks.
pub fn glue_box(at: [f64; 3], nbt: &Nbt) -> Option<GlueBox> {
    if kind(nbt) != GLUE {
        return None;
    }
    let (from, to) = (point(nbt.get("From"))?, point(nbt.get("To"))?);
    let min = [0, 1, 2].map(|i| (at[i] + from[i].min(to[i])).round() as i32);
    let max = [0, 1, 2].map(|i| (at[i] + from[i].max(to[i])).round() as i32 - 1);
    (0..3).all(|i| min[i] <= max[i]).then_some(GlueBox { min, max })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(kind: &str, pos: [f64; 3], more: &[(&str, Nbt)]) -> Entity {
        let mut nbt = Nbt::compound();
        nbt.put("id", Nbt::string(kind));
        for (key, value) in more {
            nbt.put(key, value.clone());
        }
        Entity { pos, block_pos: block_of(pos), nbt }
    }

    fn stack(item: &str, parts: &[(&str, Nbt)]) -> Nbt {
        let mut tag = Nbt::compound();
        tag.put("id", Nbt::string(item));
        tag.put("count", Nbt::Int(1));
        let mut components = Nbt::compound();
        for (key, value) in parts {
            components.put(key, value.clone());
        }
        tag.put("components", components);
        tag
    }

    #[test]
    fn the_quill_keeps_what_hangs_and_stands_and_no_cows() {
        let mut frame = entity(ITEM_FRAME, [0.0; 3], &[("block_pos", Nbt::IntArray(vec![11, 21, 31]))]).nbt;
        frame.put("Pos", Nbt::doubles(&[11.5, 21.5, 31.03125]));
        frame.put("UUID", Nbt::IntArray(vec![1, 2, 3, 4]));
        frame.remove("id");
        let kept = from_world([10, 20, 30], ITEM_FRAME, &frame).unwrap();
        assert_eq!(kind(&kept.nbt), ITEM_FRAME);
        assert_eq!((kept.pos, kept.block_pos), ([1.5, 1.5, 1.03125], [1, 1, 1]));
        assert_eq!(kept.nbt.get("UUID"), None);
        let mut cow = entity("minecraft:cow", [0.0; 3], &[]).nbt;
        cow.put("Pos", Nbt::doubles(&[11.5, 21.0, 31.5]));
        assert_eq!(from_world([10, 20, 30], "minecraft:cow", &cow), None);
    }

    #[test]
    fn a_frame_turns_with_the_wall_it_hangs_on() {
        // Hung on the south side of the block at 1 0 0: it stands at 1 0 1 facing south.
        let frame = entity(ITEM_FRAME, [1.5, 0.5, 1.03125], &[("Facing", Nbt::Byte(3))]);
        let turned = laid_out(&frame, Mirror::None, Rotation::Clockwise90);
        assert_eq!(turned.block_pos, transform_pos([1, 0, 1], Mirror::None, Rotation::Clockwise90));
        assert_eq!(turned.nbt.get("Facing"), Some(&Nbt::Byte(4)), "south turned clockwise is west");
        assert_eq!(block_of(turned.pos), turned.block_pos);
        let flipped = laid_out(&frame, Mirror::LeftRight, Rotation::None);
        assert_eq!(flipped.nbt.get("Facing"), Some(&Nbt::Byte(2)));
        assert_eq!(flipped.block_pos, [1, 0, -1]);
        // One on the floor keeps lying there.
        let floor = entity(GLOW_ITEM_FRAME, [0.5, 0.03125, 0.5], &[("Facing", Nbt::Byte(1))]);
        assert_eq!(laid_out(&floor, Mirror::None, Rotation::Clockwise90).nbt.get("Facing"), Some(&Nbt::Byte(1)));
        let (at, nbt) = landing(&turned, [100, 60, 100]);
        assert_eq!(nbt.get("block_pos"), Some(&Nbt::IntArray(vec![99, 60, 101])));
        assert_eq!(block_of(at), [99, 60, 101]);
    }

    #[test]
    fn a_painting_and_a_stand_turn_too() {
        let painting = entity(PAINTING, [0.5, 0.5, 0.03125], &[("facing", Nbt::Byte(0))]);
        assert_eq!(laid_out(&painting, Mirror::None, Rotation::Clockwise90).nbt.get("facing"), Some(&Nbt::Byte(1)));
        let look = Nbt::List(vec![Nbt::Float(45.0), Nbt::Float(0.0)]);
        let stand = entity(ARMOR_STAND, [0.5, 0.0, 0.5], &[("Rotation", look)]);
        let yaw = |e: Entity| e.nbt.get("Rotation").unwrap().as_list().unwrap()[0].as_f64().unwrap();
        assert_eq!(yaw(laid_out(&stand, Mirror::None, Rotation::Clockwise90)), 135.0);
        assert_eq!(yaw(laid_out(&stand, Mirror::LeftRight, Rotation::None)), 135.0);
        assert_eq!(yaw(laid_out(&stand, Mirror::FrontBack, Rotation::None)), 315.0);
    }

    #[test]
    fn what_an_entity_costs() {
        let named = stack("minecraft:diamond_sword", &[
            ("minecraft:custom_name", Nbt::string("x")),
            ("minecraft:damage", Nbt::Int(3)),
        ]);
        let frame = laid_out(&entity(ITEM_FRAME, [0.5; 3], &[("Item", named)]), Mirror::None, Rotation::None);
        let sword = stack("minecraft:diamond_sword", &[("minecraft:damage", Nbt::Int(3))]);
        assert_eq!(needs(&frame.nbt), Some(vec![Need::Item(ITEM_FRAME.into(), 1), Need::Exact(sword)]));
        assert_eq!(needs(&entity(GLOW_ITEM_FRAME, [0.5; 3], &[]).nbt).unwrap().len(), 1);
        let mut worn = Nbt::compound();
        worn.put("head", stack("minecraft:iron_helmet", &[]));
        let stand = laid_out(&entity(ARMOR_STAND, [0.5; 3], &[("equipment", worn)]), Mirror::None, Rotation::None);
        let items: Vec<String> = needs(&stand.nbt).unwrap().iter().map(|n| n.item().to_owned()).collect();
        assert_eq!(items, [ARMOR_STAND, "minecraft:iron_helmet"]);
        // As 1.21.1 saves one.
        let (none, sword) = (Nbt::compound(), stack("minecraft:iron_sword", &[]));
        let hands = Nbt::List(vec![none.clone(), sword]);
        let armor = Nbt::List(vec![none.clone(), none.clone(), none, stack("minecraft:iron_helmet", &[])]);
        let old = entity(ARMOR_STAND, [0.5; 3], &[("HandItems", hands), ("ArmorItems", armor)]);
        let old = laid_out(&old, Mirror::None, Rotation::None);
        let items: Vec<String> = needs(&old.nbt).unwrap().iter().map(|n| n.item().to_owned()).collect();
        assert_eq!(items, [ARMOR_STAND, "minecraft:iron_sword", "minecraft:iron_helmet"]);
        assert_eq!(needs(&entity(PAINTING, [0.5; 3], &[]).nbt), None);
        assert_eq!(needs(&entity(GLUE, [0.5; 3], &[]).nbt), Some(vec![Need::Use(GLUE.into())]));
    }

    #[test]
    fn glue_is_cropped_saved_turned_and_read_back() {
        let glue = [
            GlueBox { min: [8, 20, 30], max: [12, 21, 30] },
            // Only one block of it lies inside, and none of the last.
            GlueBox { min: [10, 20, 30], max: [10, 25, 30] },
            GlueBox { min: [50, 20, 30], max: [52, 20, 30] },
        ];
        let kept = glue_within([10, 20, 30], [4, 1, 4], &glue);
        assert_eq!(kept.len(), 1);
        let straight = laid_out(&kept[0], Mirror::None, Rotation::None);
        assert_eq!(glue_box(straight.pos, &straight.nbt), Some(GlueBox { min: [0, 0, 0], max: [2, 0, 0] }));
        for rotation in [Rotation::Clockwise90, Rotation::Clockwise180, Rotation::Counterclockwise90] {
            for mirror in [Mirror::None, Mirror::LeftRight, Mirror::FrontBack] {
                let turned = laid_out(&kept[0], mirror, rotation);
                let ends = [[0, 0, 0], [2, 0, 0]].map(|at| transform_pos(at, mirror, rotation));
                assert_eq!(glue_box(turned.pos, &turned.nbt), Some(GlueBox::span(ends[0], ends[1])));
            }
        }
    }
}
