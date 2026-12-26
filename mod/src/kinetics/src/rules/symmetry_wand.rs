//! The Wand of Symmetry (`SymmetryWandItem`, `SymmetryHandler`, `SymmetryMirror`, `PlaneMirror`,
//! `CrossPlaneMirror`, `TriplePlaneMirror`, `EmptyMirror`): where a placement or a break is copied to, how a
//! click sets the mirror, what a copy costs in survival, what the mirror looks like and the wand's screen
//! (`SymmetryWandScreen`).
//!
//! The turns of a block state are in `symmetry_wand_state`.
//!
//! Create takes one item more than the copies when the player holds the block: the held stack is a new one after that, so
//! the game's own cost of the placement goes to the old one and is lost. The placement and each copy cost one item in the
//! end, and that is what is charged here.
//!
//! Known difference from Create, for the README: the big wand Create draws beside its screen is left out, as its place
//! (448 pixels down) is off the window on any screen Create's own runs at.

use super::gui_textures::Gui;
use super::gui_textures_screens::WAND_OF_SYMMETRY;
use super::held_item;
use super::sandpaper_hand::Op;
use super::schematic_facts::ITEM_OF;
use super::trains::station_screen::Rect;
use super::symmetry_wand_state::{self as state, Turn};

/// `CEquipment.maxSymmetryWandRange` (default 50): the farthest a block may be from the mirror.
pub const MAX_RANGE: f64 = 50.0;

/// The data components (`AllDataComponents.SYMMETRY_WAND`, `SYMMETRY_WAND_ENABLE`).
pub const COMPONENT: &str = "create:symmetry_wand";
pub const ENABLE_COMPONENT: &str = "create:symmetry_wand_enable";

/// `SymmetryMirror.EMPTY`, `PLANE`, `CROSS_PLANE`, `TRIPLE_PLANE`: the codec's `type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Empty,
    Plane,
    CrossPlane,
    TriplePlane,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Empty => "empty",
            Kind::Plane => "plane",
            Kind::CrossPlane => "cross_plane",
            Kind::TriplePlane => "triple_plane",
        }
    }

    /// `SymmetryMirror.create`: an unknown type is the empty mirror.
    pub fn from_name(name: &str) -> Kind {
        match name {
            "plane" => Kind::Plane,
            "cross_plane" => Kind::CrossPlane,
            "triple_plane" => Kind::TriplePlane,
            _ => Kind::Empty,
        }
    }

    /// How many orientations the type has (`Align.values().length`; the triple plane takes none).
    pub fn orientations(self) -> i32 {
        match self {
            Kind::Plane | Kind::CrossPlane => 2,
            Kind::Empty | Kind::TriplePlane => 1,
        }
    }

    /// The screen's words, under `create.`.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Empty | Kind::Plane => "symmetry.mirror.plane",
            Kind::CrossPlane => "symmetry.mirror.doublePlane",
            Kind::TriplePlane => "symmetry.mirror.triplePlane",
        }
    }

    /// `getAlignToolTips`, by orientation index, under `create.`.
    pub fn orientation_labels(self) -> &'static [&'static str] {
        match self {
            Kind::Empty | Kind::Plane => &["orientation.alongZ", "orientation.alongX"],
            Kind::CrossPlane => &["orientation.orthogonal", "orientation.diagonal"],
            Kind::TriplePlane => &["orientation.horizontal"],
        }
    }
}

/// A wand's mirror: `SymmetryMirror` with its codec's fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mirror {
    pub kind: Kind,
    /// `orientation_index`.
    pub orientation: i32,
    /// `position`: always a block corner (`BlockPos` as a `Vec3`).
    pub position: [i32; 3],
    /// The mirror's own `enable`.
    pub enable: bool,
}

impl Mirror {
    /// `checkComponents`: a wand with no mirror holds an empty one at the origin.
    pub const EMPTY: Mirror = Mirror { kind: Kind::Empty, orientation: 0, position: [0; 3], enable: true };

    /// `SymmetryMirror.create(orientationIndex, position, type, enable)`: the index is kept inside the type's range.
    pub fn from_fields(orientation: i32, position: [f64; 3], kind: &str, enable: bool) -> Mirror {
        let kind = Kind::from_name(kind);
        Mirror {
            kind,
            orientation: orientation.clamp(0, kind.orientations() - 1),
            position: [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32],
            enable,
        }
    }

    /// A fresh mirror of `kind` at `position` (`new PlaneMirror(pos)`): orientation 0, enabled.
    pub fn new(kind: Kind, position: [i32; 3]) -> Mirror {
        Mirror { kind, orientation: 0, position, enable: true }
    }

    /// The mirror as the screen and the messages carry it: `kind orientation x y z`.
    pub fn encode(&self) -> String {
        let [x, y, z] = self.position;
        format!("{} {} {x} {y} {z}", self.kind.name(), self.orientation)
    }

    pub fn decode(text: &str) -> Option<Mirror> {
        let mut parts = text.split(' ');
        let kind = parts.next()?;
        let mut number = || parts.next()?.parse::<i32>().ok();
        let (orientation, position) = (number()?, [number()?, number()?, number()?]);
        Some(Mirror::from_fields(orientation, position.map(f64::from), kind, true))
    }
}

// ---- Placing the mirror -------------------------------------------------------------------------------------------

/// `Direction.fromYRot`: the horizontal direction a yaw looks along (`south` at 0, `west` at 90).
pub fn direction_of_yaw(yaw: f32) -> &'static str {
    match ((f64::from(yaw) / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}

/// `SymmetryWandItem.useOn` without a sneak: the mirror after a click on the block `clicked` from `face`, `previous`
/// being what the wand held. `facing` is `player.getDirection()` and `head_yaw` `getYHeadRot`.
pub fn click(previous: Mirror, clicked: [i32; 3], face: [i32; 3], facing: &str, head_yaw: f32) -> Mirror {
    let position = [clicked[0] + face[0], clicked[1] + face[1], clicked[2] + face[2]];
    let along_z = facing == "north" || facing == "south";
    if previous.kind == Kind::Empty {
        // A new plane mirror: XY when the player faces north or south, YZ otherwise.
        return Mirror { kind: Kind::Plane, orientation: i32::from(!along_z), position, enable: true };
    }
    let mut mirror = Mirror { position, ..previous };
    match previous.kind {
        Kind::Plane => mirror.orientation = i32::from(!along_z),
        Kind::CrossPlane => {
            let abs = (head_yaw % 90.0).abs();
            let diagonal = abs > 22.0 && abs < 45.0 + 22.0;
            mirror.orientation = i32::from(diagonal);
        }
        Kind::TriplePlane | Kind::Empty => {}
    }
    mirror
}

// ---- The screen ---------------------------------------------------------------------------------------------------

/// `AllGuiTextures.WAND_OF_SYMMETRY`.
pub const WINDOW: Gui = WAND_OF_SYMMETRY;
/// `SymmetryMirror.getMirrors`: what the first selector goes through.
pub const KINDS: [Kind; 3] = [Kind::Plane, Kind::CrossPlane, Kind::TriplePlane];
pub const TYPE: Rect = Rect { x: 45, y: 21, w: 109, h: 18 };
pub const TYPE_LABEL: (i32, i32) = (51, 28);
pub const ALIGN: Rect = Rect { x: 45, y: 43, w: 109, h: 18 };
pub const ALIGN_LABEL: (i32, i32) = (51, 50);
pub const CONFIRM: Rect = Rect { x: WINDOW.w - 33, y: WINDOW.h - 24, w: 18, h: 18 };
/// The corner of the square the mirror is drawn in: `renderBlock` puts the model's lower left corner at (26, 39).
pub const MODEL_AT: (i32, i32) = (26, 23);
pub const TITLE_COLOUR: u32 = 0x59_2424;

/// `guiLeft`, `guiTop`, moved by `setWindowOffset(-20, 0)`.
pub fn corner(size: [i32; 2]) -> (i32, i32) {
    ((size[0] - WINDOW.w) / 2 - 20, (size[1] - WINDOW.h) / 2)
}

/// What the screen starts with: an empty mirror shows as a plane.
pub fn shown(mirror: Mirror) -> Mirror {
    if mirror.kind == Kind::Empty { Mirror::new(Kind::Plane, mirror.position) } else { mirror }
}

/// The type selector's wheel (`up`: towards the top of the list): another type is a fresh mirror at the same place.
pub fn scroll_kind(mirror: Mirror, up: bool) -> Mirror {
    let at = KINDS.iter().position(|kind| *kind == mirror.kind).unwrap_or(0);
    let next = KINDS[if up { at.saturating_sub(1) } else { (at + 1).min(KINDS.len() - 1) }];
    if next == mirror.kind { mirror } else { Mirror::new(next, mirror.position) }
}

/// The orientation selector's wheel.
pub fn scroll_orientation(mirror: Mirror, up: bool) -> Mirror {
    let step = if up { -1 } else { 1 };
    Mirror { orientation: (mirror.orientation + step).clamp(0, mirror.kind.orientations() - 1), ..mirror }
}

/// `ConfigureSymmetryWandPacket`: the wand's mirror takes the type and the orientation the screen chose. Its place stays.
pub fn configured(held: Mirror, chosen: Mirror) -> Mirror {
    Mirror { position: held.position, ..shown(chosen) }
}

/// The item model (`tools/content/symmetry_wand.py`) that shows the mirror in the screen, turned as Create draws it there.
pub fn icon(mirror: &Mirror) -> &'static str {
    match (mirror.kind, mirror.orientation) {
        (Kind::Empty | Kind::Plane, 0) => "create:symmetry_mirror/plane_0",
        (Kind::Empty | Kind::Plane, _) => "create:symmetry_mirror/plane_1",
        (Kind::CrossPlane, 0) => "create:symmetry_mirror/crossplane_0",
        (Kind::CrossPlane, _) => "create:symmetry_mirror/crossplane_1",
        (Kind::TriplePlane, _) => "create:symmetry_mirror/tripleplane_0",
    }
}

// ---- Copies ---------------------------------------------------------------------------------------------------------

/// `SymmetryMirror.flipX(BlockPos)` and the others: a position turned about the mirror.
pub fn flip(mirror: [i32; 3], pos: [i32; 3], turn: Turn) -> [i32; 3] {
    let (dx, dz) = (pos[0] - mirror[0], pos[2] - mirror[2]);
    match turn {
        Turn::X => [pos[0] - 2 * dx, pos[1], pos[2]],
        Turn::Z => [pos[0], pos[1], pos[2] - 2 * dz],
        Turn::D2 => [pos[0] - dx + dz, pos[1], pos[2] - dz + dx],
        Turn::D1 => [pos[0] - dx - dz, pos[1], pos[2] - dz - dx],
    }
}

/// A copy of a block: where, and the turns its state takes, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub pos: [i32; 3],
    pub turns: Vec<Turn>,
}

/// The turn lists of `SymmetryMirror.process(pos, block)`, in the order each type puts them in its result map. A copy
/// is `flipA(flipB(x))`: the turns apply innermost first.
fn recipes(kind: Kind, orientation: i32) -> Vec<Vec<Turn>> {
    use Turn::{D1, D2, X, Z};
    match (kind, orientation) {
        (Kind::Empty, _) => vec![],
        // `PlaneMirror`: XY (0) flips z, YZ (1) flips x.
        (Kind::Plane, 0) => vec![vec![Z]],
        (Kind::Plane, _) => vec![vec![X]],
        // `CrossPlaneMirror`: Y (0) flips x and z, D (1) the two diagonals.
        (Kind::CrossPlane, 0) => vec![vec![X], vec![Z], vec![Z, X]],
        (Kind::CrossPlane, _) => vec![vec![D1], vec![D2], vec![D2, D1]],
        // `TriplePlaneMirror`.
        (Kind::TriplePlane, _) => {
            vec![vec![X], vec![Z], vec![Z, X], vec![D1], vec![X, D1], vec![Z, D1], vec![Z, X, D1]]
        }
    }
}

/// `SymmetryMirror.process(blocks)` for one block at `pos`: the other places it is copied to. Where two flips land
/// on one place the later one wins (they go into a map in order), and the block's own place is never a copy
/// (`SymmetryWandItem.apply` skips it).
pub fn copies(mirror: &Mirror, pos: [i32; 3]) -> Vec<Copy> {
    let mut result: Vec<Copy> = Vec::new();
    for turns in recipes(mirror.kind, mirror.orientation) {
        let mut at = pos;
        for turn in &turns {
            at = flip(mirror.position, at, *turn);
        }
        let copy = Copy { pos: at, turns };
        match result.iter_mut().find(|c| c.pos == at) {
            Some(existing) => *existing = copy,
            None => result.push(copy),
        }
    }
    result.retain(|c| c.pos != pos);
    result
}

/// The copies of a placed state: where each goes and the state's text turned.
pub fn copies_of_state(mirror: &Mirror, pos: [i32; 3], state_text: &str) -> Vec<([i32; 3], String)> {
    copies(mirror, pos).into_iter().map(|c| (c.pos, state::turned(state_text, &c.turns))).collect()
}

/// `mirrorPos.distanceTo(Vec3.atLowerCornerOf(pos)) > range` returns without doing anything.
pub fn in_range(mirror: &Mirror, pos: [i32; 3]) -> bool {
    let d: [f64; 3] = std::array::from_fn(|i| f64::from(pos[i] - mirror.position[i]));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= MAX_RANGE
}

// ---- Survival ---------------------------------------------------------------------------------------------------

/// How many items `BlockHelper.findAndRemoveInInventory` wants for a block state: a double slab takes two, eggs,
/// pickles and candles one per count, and a vine or glow lichen one per side it grows on.
pub fn item_cost(state_text: &str) -> u32 {
    let (name, props) = state::parse(state_text);
    let mut amount: u32 = 1;
    if props.get("type").is_some_and(|t| t == "double") {
        amount *= 2;
    }
    for key in ["eggs", "pickles", "candles"] {
        if let Some(n) = props.get(key).and_then(|v| v.parse::<u32>().ok()) {
            amount *= n;
        }
    }
    if name == "minecraft:vine" || name == "minecraft:glow_lichen" {
        let sides = ["up", "north", "east", "south", "west", "down"]
            .iter()
            .filter(|s| props.get(**s).is_some_and(|v| v == "true"))
            .count() as u32;
        amount = (amount + sides).saturating_sub(1).max(1);
    }
    amount
}

/// `BlockItem.BY_BLOCK`: the item that places `block`; none for a block no item does (such a block isn't copied).
pub fn item_for(block: &str) -> Option<&str> {
    match ITEM_OF.binary_search_by(|(name, _)| (*name).cmp(block)) {
        Ok(at) => Some(ITEM_OF[at].1).filter(|item| !item.is_empty()),
        Err(_) => Some(block),
    }
}

/// Which slots to take `need` items from, `slots` being (slot, count) of every stack of the item in the order to try
/// them (the held slot first, as `findAndRemoveInInventory` does). `None` when they don't add up to `need`.
pub fn take_plan(slots: &[(usize, u32)], need: u32) -> Option<Vec<(usize, u32)>> {
    let mut left = need;
    let mut plan = Vec::new();
    for &(slot, count) in slots {
        if left == 0 {
            break;
        }
        let taken = count.min(left);
        if taken > 0 {
            plan.push((slot, taken));
            left -= taken;
        }
    }
    (left == 0).then_some(plan)
}

/// `ItemStack.mineBlock` of the tool a survival player breaks a copy with: how much it wears. Swords, tridents and maces
/// lose two, the tools one, anything else and a block that breaks at once nothing.
pub fn mining_wear(item: &str, hardness: f32) -> i32 {
    if hardness == 0.0 {
        return 0;
    }
    let path = item.rsplit_once(':').map_or(item, |(_, path)| path);
    let is = |kinds: &[&str]| kinds.iter().any(|kind| path == *kind || path.ends_with(&format!("_{kind}")));
    if is(&["sword", "trident", "mace"]) {
        2
    } else {
        i32::from(is(&["pickaxe", "axe", "shovel", "hoe", "shears"]))
    }
}

// ---- Effects and drawing ------------------------------------------------------------------------------------

/// How far off a copy's sparks are sent (vanilla draws a particle 32 blocks off at most; Create tells whoever tracks the
/// player).
pub const SEEN_FROM: f64 = 100.0;
/// `SymmetryHandler.onClientTick`: a spark rises from the mirror every ten ticks.
pub const SPARK_TICKS: i64 = 10;

/// `SymmetryHandler.drawEffect`: the line from the mirror to a changed block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effect {
    /// White dust every 0.8 blocks, from the third step to the second last.
    pub dust: Vec<[f64; 3]>,
    /// An end rod's spark near the mirror and one at the block. None when the block is at the mirror itself.
    pub sparks: Vec<[f64; 3]>,
}

pub fn effect(from: [i32; 3], to: [i32; 3]) -> Effect {
    let diff: [f64; 3] = std::array::from_fn(|i| f64::from(to[i]) - f64::from(from[i]));
    let length = diff.iter().map(|d| d * d).sum::<f64>().sqrt();
    if length == 0.0 {
        return Effect::default();
    }
    let density = 0.8;
    let steps = (length / density) as i32;
    let at = |i: i32| std::array::from_fn(|k| f64::from(from[k]) + 0.5 + diff[k] / length * density * f64::from(i));
    Effect { dust: (3..steps - 1).map(at).collect(), sparks: vec![at(2), at(steps)] }
}

/// The spark's place and motion, from three rolls.
pub fn spark(mirror: [i32; 3], rolls: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let [x, y, z] = mirror.map(f64::from);
    (
        [x + 0.5 + (rolls[0] - 0.5) * 0.3, y + 0.25, z + 0.5 + (rolls[1] - 0.5) * 0.3],
        [0.0, rolls[2] / 8.0, 0.0],
    )
}

/// `SymmetryMirror.getModel` (`AllPartialModels.SYMMETRY_PLANE`, `SYMMETRY_CROSSPLANE`, `SYMMETRY_TRIPLEPLANE`).
pub const MODELS: [&str; 3] =
    ["create:block/symmetry_effect/plane", "create:block/symmetry_effect/crossplane", "create:block/symmetry_effect/tripleplane"];

pub fn model(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Empty => return None,
        Kind::Plane => MODELS[0],
        Kind::CrossPlane => MODELS[1],
        Kind::TriplePlane => MODELS[2],
    })
}

/// `applyModelTransform`: how far the model is turned about the block's middle, in degrees.
pub fn turn(mirror: &Mirror) -> f32 {
    match (mirror.kind, mirror.orientation) {
        (_, 0) | (Kind::TriplePlane | Kind::Empty, _) => 0.0,
        (Kind::Plane, _) => 90.0,
        (Kind::CrossPlane, _) => 45.0,
    }
}

/// `SymmetryHandler.onRenderWorld`: the model's place in its block, `time` being the render time in ticks: a fifth of a
/// block up, swaying by `sin(time / 16) / 5`.
pub fn pose(mirror: &Mirror, time: f64) -> [f32; 12] {
    let sway = (time / 16.0).sin() / 5.0;
    held_item::matrix(&[Op::Translate([0.0, sway as f32 + 0.2, 0.0]), Op::Rotate([0.0, 1.0, 0.0], turn(mirror))])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: Kind, orientation: i32) -> Mirror {
        Mirror { kind, orientation, position: [10, 64, 10], enable: true }
    }

    fn positions(m: &Mirror, pos: [i32; 3]) -> Vec<[i32; 3]> {
        let mut out: Vec<[i32; 3]> = copies(m, pos).into_iter().map(|c| c.pos).collect();
        out.sort();
        out
    }

    #[test]
    fn a_plane_reflects_across_its_block() {
        // XY flips z: the plane stands through the block at z = 10.
        assert_eq!(positions(&at(Kind::Plane, 0), [12, 65, 13]), vec![[12, 65, 7]]);
        assert_eq!(positions(&at(Kind::Plane, 1), [12, 65, 13]), vec![[8, 65, 13]]);
        // A block on the plane has no copy.
        assert!(positions(&at(Kind::Plane, 0), [12, 65, 10]).is_empty());
    }

    #[test]
    fn a_cross_copies_to_every_quarter() {
        assert_eq!(positions(&at(Kind::CrossPlane, 0), [12, 65, 13]), vec![[8, 65, 7], [8, 65, 13], [12, 65, 7]]);
        // Diagonal: swapping (dx, dz), (-dz, -dx) and (-dx, -dz).
        assert_eq!(positions(&at(Kind::CrossPlane, 1), [12, 65, 13]), vec![[7, 65, 8], [8, 65, 7], [13, 65, 12]]);
    }

    #[test]
    fn a_block_on_a_crosss_axis_has_fewer_copies_and_the_later_flip_wins() {
        // On the x axis (z = 10): flipX gives itself (skipped), flipZ itself too, flipX(flipZ) the far side.
        let found = copies(&at(Kind::CrossPlane, 0), [12, 65, 10]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].pos, [8, 65, 10]);
        assert_eq!(found[0].turns, vec![Turn::Z, Turn::X]);
        // Off the axes, the one at (-dx, dz) takes its flip alone and the one at (-dx, -dz) both.
        let found = copies(&at(Kind::CrossPlane, 0), [12, 65, 13]);
        let far = found.iter().find(|c| c.pos == [8, 65, 7]).unwrap();
        assert_eq!(far.turns, vec![Turn::Z, Turn::X]);
    }

    #[test]
    fn a_triple_plane_makes_the_other_seven() {
        let found = positions(&at(Kind::TriplePlane, 0), [13, 65, 11]);
        assert_eq!(found.len(), 7);
        // The eight form the square's symmetries of (3, 1): (+-3, +-1) and (+-1, +-3).
        let mut offsets: Vec<[i32; 2]> = found.iter().map(|p| [p[0] - 10, p[2] - 10]).collect();
        offsets.push([3, 1]);
        offsets.sort();
        assert_eq!(
            offsets,
            vec![[-3, -1], [-3, 1], [-1, -3], [-1, 3], [1, -3], [1, 3], [3, -1], [3, 1]]
        );
    }

    #[test]
    fn an_empty_mirror_copies_nothing() {
        assert!(copies(&Mirror::EMPTY, [1, 2, 3]).is_empty());
    }

    #[test]
    fn states_are_turned_with_their_copies() {
        let found = copies_of_state(&at(Kind::Plane, 0), [12, 65, 13], "minecraft:furnace[facing=north,lit=false]");
        assert_eq!(found, vec![([12, 65, 7], "minecraft:furnace[facing=south,lit=false]".to_owned())]);
        let found = copies_of_state(&at(Kind::Plane, 1), [12, 65, 13], "minecraft:oak_log[axis=x]");
        assert_eq!(found, vec![([8, 65, 13], "minecraft:oak_log[axis=x]".to_owned())]);
    }

    #[test]
    fn the_range_is_fifty_blocks() {
        let m = at(Kind::Plane, 0);
        assert!(in_range(&m, [10, 64, 60]));
        assert!(!in_range(&m, [10, 64, 61]));
        assert!(in_range(&m, [40, 64, 50]), "a 30-40-50 triangle is just in");
        assert!(!in_range(&m, [41, 64, 50]));
    }

    #[test]
    fn a_first_click_makes_a_plane_facing_the_player() {
        let made = click(Mirror::EMPTY, [5, 64, 5], [0, 1, 0], "north", 180.0);
        assert_eq!((made.kind, made.orientation, made.position), (Kind::Plane, 0, [5, 65, 5]));
        let made = click(Mirror::EMPTY, [5, 64, 5], [1, 0, 0], "east", -90.0);
        assert_eq!((made.kind, made.orientation, made.position), (Kind::Plane, 1, [6, 64, 5]));
    }

    #[test]
    fn a_later_click_keeps_the_type_and_moves_the_mirror() {
        let tri = at(Kind::TriplePlane, 0);
        assert_eq!(click(tri, [0, 0, 0], [0, 1, 0], "west", 90.0).position, [0, 1, 0]);
        // A cross: diagonal when the head yaw is a diagonal one.
        let cross = at(Kind::CrossPlane, 0);
        assert_eq!(click(cross, [0, 0, 0], [0, 1, 0], "south", 45.0).orientation, 1);
        assert_eq!(click(cross, [0, 0, 0], [0, 1, 0], "south", 90.0).orientation, 0);
        assert_eq!(click(cross, [0, 0, 0], [0, 1, 0], "south", -135.0).orientation, 1);
        assert_eq!(click(cross, [0, 0, 0], [0, 1, 0], "south", 20.0).orientation, 0);
        // A plane follows the facing again.
        let plane = at(Kind::Plane, 0);
        assert_eq!(click(plane, [0, 0, 0], [0, 1, 0], "east", -90.0).orientation, 1);
    }

    #[test]
    fn yaw_names_the_direction() {
        assert_eq!(direction_of_yaw(0.0), "south");
        assert_eq!(direction_of_yaw(90.0), "west");
        assert_eq!(direction_of_yaw(180.0), "north");
        assert_eq!(direction_of_yaw(-90.0), "east");
        assert_eq!(direction_of_yaw(44.0), "south");
        assert_eq!(direction_of_yaw(46.0), "west");
        assert_eq!(direction_of_yaw(-180.0), "north");
    }

    #[test]
    fn the_screen_steps_the_type_and_the_orientation_and_stops_at_the_ends() {
        let plane = at(Kind::Plane, 1);
        assert_eq!(scroll_kind(plane, true), plane, "the top of the list keeps the orientation");
        let cross = scroll_kind(plane, false);
        assert_eq!((cross.kind, cross.orientation, cross.position), (Kind::CrossPlane, 0, [10, 64, 10]));
        let triple = scroll_kind(cross, false);
        assert_eq!(triple.kind, Kind::TriplePlane);
        assert_eq!(scroll_kind(triple, false), triple);
        assert_eq!(scroll_orientation(cross, false).orientation, 1);
        assert_eq!(scroll_orientation(scroll_orientation(cross, false), false).orientation, 1);
        assert_eq!(scroll_orientation(cross, true).orientation, 0);
        assert_eq!(scroll_orientation(triple, false).orientation, 0);
        for kind in KINDS {
            assert_eq!(kind.orientation_labels().len() as i32, kind.orientations());
        }
    }

    #[test]
    fn the_screen_starts_with_a_plane_and_leaves_the_mirror_where_it_is() {
        assert_eq!(shown(Mirror::EMPTY).kind, Kind::Plane);
        let chosen = Mirror { kind: Kind::CrossPlane, orientation: 1, position: [0; 3], enable: true };
        let set = configured(at(Kind::Plane, 0), chosen);
        assert_eq!((set.kind, set.orientation, set.position), (Kind::CrossPlane, 1, [10, 64, 10]));
        assert_eq!(Mirror::decode(&set.encode()), Some(set));
        assert_eq!(Mirror::decode("plane 0 1 2"), None);
        assert_eq!(corner([640, 360]), (206, 129));
    }

    #[test]
    fn a_wall_torch_is_a_torch_and_water_has_no_item() {
        assert_eq!(item_for("minecraft:wall_torch"), Some("minecraft:torch"));
        assert_eq!(item_for("minecraft:water"), None);
        assert_eq!(item_for("create:cogwheel"), Some("create:cogwheel"));
    }

    #[test]
    fn a_copy_wears_the_tool_it_is_broken_with() {
        assert_eq!(mining_wear("minecraft:iron_pickaxe", 1.5), 1);
        assert_eq!(mining_wear("minecraft:shears", 0.2), 1);
        assert_eq!(mining_wear("minecraft:iron_sword", 1.5), 2);
        assert_eq!(mining_wear("minecraft:iron_pickaxe", 0.0), 0);
        assert_eq!(mining_wear("create:extendo_grip", 1.5), 0);
        assert_eq!(mining_wear("minecraft:stick", 1.5), 0);
    }

    #[test]
    fn fields_round_trip_and_stay_in_range() {
        let m = Mirror::from_fields(1, [3.0, 70.0, -4.0], "cross_plane", true);
        assert_eq!(m, Mirror { kind: Kind::CrossPlane, orientation: 1, position: [3, 70, -4], enable: true });
        assert_eq!(Mirror::from_fields(9, [0.0; 3], "triple_plane", false).orientation, 0);
        assert_eq!(Mirror::from_fields(0, [0.0; 3], "nonsense", true).kind, Kind::Empty);
        assert_eq!(Kind::from_name(Kind::TriplePlane.name()), Kind::TriplePlane);
    }

    #[test]
    fn costs_follow_the_block_helper() {
        assert_eq!(item_cost("minecraft:stone"), 1);
        assert_eq!(item_cost("minecraft:oak_slab[type=double]"), 2);
        assert_eq!(item_cost("minecraft:oak_slab[type=bottom]"), 1);
        assert_eq!(item_cost("minecraft:candle[candles=3,lit=false]"), 3);
        assert_eq!(item_cost("minecraft:vine[up=true,north=true,east=false,south=true,west=false]"), 3);
        assert_eq!(item_cost("minecraft:vine[up=false,north=true]"), 1);
    }

    #[test]
    fn a_take_plan_walks_the_slots() {
        assert_eq!(take_plan(&[(3, 2), (0, 5)], 4), Some(vec![(3, 2), (0, 2)]));
        assert_eq!(take_plan(&[(3, 2)], 3), None);
        assert_eq!(take_plan(&[], 0), Some(vec![]));
    }

    #[test]
    fn the_effect_is_dust_along_the_line_and_a_spark_at_each_end() {
        let line = effect([0, 0, 0], [10, 0, 0]);
        // 10 / 0.8 = 12 steps: i = 3..=10.
        assert_eq!(line.dust.len(), 8);
        assert!((line.dust[0][0] - (0.5 + 0.8 * 3.0)).abs() < 1e-9);
        assert!((line.sparks[0][0] - (0.5 + 1.6)).abs() < 1e-9);
        assert!((line.sparks[1][0] - (0.5 + 9.6)).abs() < 1e-9);
        assert_eq!(effect([1, 1, 1], [1, 1, 1]), Effect::default());
        assert!(effect([0, 0, 0], [1, 0, 0]).dust.is_empty());
        let (place, motion) = spark([10, 64, 10], [0.5, 1.0, 1.0]);
        assert_eq!((place, motion), ([10.5, 64.25, 10.65], [0.0, 0.125, 0.0]));
    }

    #[test]
    fn the_model_sways_a_fifth_of_a_block_up_and_turns_about_the_middle() {
        let place = |m: &[f32; 12], p: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|r| (0..3).map(|c| m[r * 4 + c] * p[c]).sum::<f32>() + m[r * 4 + 3])
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-5);
        assert!(near(place(&pose(&at(Kind::Plane, 0), 0.0), [0.25, 0.0, 0.5]), [0.25, 0.2, 0.5]));
        // A quarter turn puts the plane along z.
        assert!(near(place(&pose(&at(Kind::Plane, 1), 0.0), [0.25, 0.0, 0.5]), [0.5, 0.2, 0.75]));
        let top = place(&pose(&at(Kind::TriplePlane, 0), std::f64::consts::FRAC_PI_2 * 16.0), [0.5, 0.0, 0.5]);
        assert!(near(top, [0.5, 0.4, 0.5]));
        assert_eq!(turn(&at(Kind::CrossPlane, 1)), 45.0);
        assert_eq!(model(Kind::Empty), None);
    }
}
