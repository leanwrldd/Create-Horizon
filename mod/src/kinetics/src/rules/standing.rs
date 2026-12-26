//! Where Create's blocks may stand: `canSurvive` of each block class, `FaceAttachedHorizontalDirectionalBlock`'s
//! placement and which blocks break when what they hang on goes (`updateShape`).
//!
//! `BlockItem.canPlace` asks `canSurvive` of the state it is about to place, so a block that couldn't stay is never put
//! down. Of the blocks here only the [`falls`] ones ask again when a neighbour changes through `updateShape`; the others
//! that break by themselves (`neighborChanged`) are watched by their own modules.
//!
//! Left to their own modules: the belt tunnels (`BeltTunnelItem.canPlace` asks less than `canSurvive`), the Steam Engine
//! and the Steam Whistle (their placement picks a tank), the Cart Assembler (its item only clicks rails) and the doors (vanilla's rule).

use super::cog_placement::{Cell, Piece, World, is_valid_cogwheel_position};
use super::placement_helpers::is_metal_ladder;
use super::steam_engine::nearest_looking_directions;
use crate::{Axis, Dir, Pos};

/// What a rule reads of the blocks around.
pub trait Around {
    /// The block's id; `None` where nothing can be read (not loaded), which refuses nothing.
    fn block(&self, pos: Pos) -> Option<String>;
    fn property(&self, pos: Pos, key: &str) -> Option<String>;
    /// `BlockState.canBeReplaced()`.
    fn replaceable(&self, pos: Pos) -> bool;
    /// The boxes of `getCollisionShape`, in blocks.
    fn collision(&self, pos: Pos) -> Vec<[f64; 6]>;
    /// `isFaceSturdy(pos, face)` (`SupportType.FULL`).
    fn sturdy(&self, pos: Pos, face: Dir) -> bool;
    /// In `minecraft:leaves`.
    fn leaves(&self, pos: Pos) -> bool;
}

fn beside(pos: Pos, side: Dir) -> Pos {
    let n = side.normal();
    std::array::from_fn(|i| pos[i] + n[i])
}

// --- blocks fixed to a floor, a wall or a ceiling -----------------------------------------------------------

/// Create's `FaceAttachedHorizontalDirectionalBlock`s placed by [`attached_placement`].
pub fn is_face_attached(block: &str) -> bool {
    matches!(
        block,
        "create:analog_lever"
            | "create:clipboard"
            | "create:factory_gauge"
            | "create:placard"
            | "create:smart_fluid_pipe"
            | "create:stock_link"
    )
}

/// `getConnectedDirection`: the way the block points from what it is fixed to.
pub fn connected(face: &str, facing: Dir) -> Dir {
    match face {
        "ceiling" => Dir::Down,
        "floor" => Dir::Up,
        _ => facing,
    }
}

/// Whether the block breaks when `updateShape` finds its support gone. (`SmartFluidPipeBlock` and `PackagerLinkBlock`
/// can survive anywhere.)
pub fn falls(block: &str) -> bool {
    matches!(block, "create:analog_lever" | "create:clipboard" | "create:factory_gauge" | "create:placard")
}

/// Whether a face-attached `block` pointing `connected` stays at `pos`.
fn is_held(block: &str, connected: Dir, pos: Pos, around: &dyn Around) -> bool {
    let support = beside(pos, connected.opposite());
    if around.block(support).is_none() {
        return true;
    }
    match block {
        // `ClipboardBlock.canSurvive`.
        "create:clipboard" => !around.replaceable(support),
        // `FactoryPanelBlock` and `PlacardBlock.canAttachLenient`.
        "create:factory_gauge" | "create:placard" => !around.collision(support).is_empty(),
        // `FaceAttachedHorizontalDirectionalBlock.canAttach`.
        "create:analog_lever" => around.sturdy(support, connected),
        _ => true,
    }
}

/// `BlockPlaceContext.getNearestLookingDirections`: the block that was clicked first (unless it is the one being
/// replaced), then the way the player looks.
pub fn looking_order(yaw: f32, pitch: f32, clicked: Dir, replace_clicked: bool) -> [Dir; 6] {
    nearest_looking_directions(yaw, pitch, clicked, replace_clicked)
}

/// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement` with each block's own turn of it: the `face` and
/// `facing` at `pos`, or `None` where it can't be put. `horizontal` is `getHorizontalDirection`.
pub fn attached_placement(
    block: &str,
    order: [Dir; 6],
    horizontal: Dir,
    pos: Pos,
    around: &dyn Around,
) -> Option<(&'static str, Dir)> {
    let look = order.into_iter().find(|look| is_held(block, look.opposite(), pos, around))?;
    Some(match look {
        Dir::Up => ("ceiling", if turned(block, "ceiling") { horizontal.opposite() } else { horizontal }),
        Dir::Down => ("floor", if turned(block, "floor") { horizontal.opposite() } else { horizontal }),
        wall => ("wall", wall.opposite()),
    })
}

/// The blocks that turn round what vanilla gives, on a floor or a ceiling.
fn turned(block: &str, face: &str) -> bool {
    match block {
        "create:clipboard" => true,
        "create:factory_gauge" | "create:placard" => face == "floor",
        "create:stock_link" => face == "ceiling",
        _ => false,
    }
}

/// `FunnelBlock.getStateForPlacement`: out of the first side that isn't another funnel's.
pub fn funnel_placement(order: [Dir; 6], pos: Pos, around: &dyn Around) -> Option<Dir> {
    super::funnel::placement_facing(order, |facing| !funnel_at(beside(pos, facing.opposite()), around))
}

/// Whether [`tool_placement`] places the block. (The Roller has its own `getStateForPlacement`.)
pub fn is_tool(block: &str) -> bool {
    matches!(block, "create:mechanical_harvester" | "create:mechanical_plough")
}

/// `AttachedActorBlock.getStateForPlacement`: out of the wall that was clicked, the same way as another tool that was, or
/// back at the player from a floor or a ceiling.
pub fn tool_placement(clicked: Dir, horizontal: Dir, pos: Pos, around: &dyn Around) -> Dir {
    if clicked.axis() == Axis::Y {
        return horizontal.opposite();
    }
    let on = beside(pos, clicked.opposite());
    let tool = around.block(on).is_some_and(|block| is_tool(&block) || block == "create:mechanical_roller");
    tool.then(|| around.property(on, "facing")).flatten().as_deref().and_then(Dir::from_name).unwrap_or(clicked)
}

// --- `canSurvive` --------------------------------------------------------------------------------------------

/// `Block.isFaceFull(shape, face)` for a shape of plain boxes: one of them, or several side by side, cover the face.
pub fn is_face_full(boxes: &[[f64; 6]], face: Dir) -> bool {
    const EDGE: f64 = 1.0e-7;
    let axis = face.axis().index();
    let positive = face.normal()[axis] > 0;
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let touching: Vec<&[f64; 6]> = boxes
        .iter()
        .filter(|b| if positive { b[axis + 3] >= 1.0 - EDGE } else { b[axis] <= EDGE })
        .collect();
    // Every cell of the grid the boxes' own edges draw has to be inside one of them.
    let cuts = |i: usize| {
        let mut at: Vec<f64> = touching.iter().flat_map(|b| [b[i], b[i + 3]]).chain([0.0, 1.0]).map(|c| c.clamp(0.0, 1.0)).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() <= EDGE);
        at
    };
    let (us, vs) = (cuts(u), cuts(v));
    !touching.is_empty()
        && us.windows(2).all(|du| {
            vs.windows(2).all(|dv| {
                let (mu, mv) = ((du[0] + du[1]) / 2.0, (dv[0] + dv[1]) / 2.0);
                touching.iter().any(|b| b[u] < mu && mu < b[u + 3] && b[v] < mv && mv < b[v + 3])
            })
        })
}

fn is_funnel(block: &str) -> bool {
    matches!(
        block,
        "create:andesite_funnel" | "create:brass_funnel" | "create:andesite_belt_funnel" | "create:brass_belt_funnel"
    )
}

fn funnel_at(pos: Pos, around: &dyn Around) -> bool {
    around.block(pos).is_some_and(|block| is_funnel(&block))
}

/// The cogwheel rules' view of the level.
struct Cogs<'a>(&'a dyn Around);

impl World for Cogs<'_> {
    fn cell(&self, pos: Pos) -> Cell {
        Cell {
            piece: self.0.block(pos).as_deref().and_then(Piece::of_block),
            axis: self.0.property(pos, "axis").as_deref().and_then(Axis::from_name),
            replaceable: self.0.replaceable(pos),
        }
    }
}

/// `canSurvive` of Create's `block` at `pos`, with its own properties from `own`; `None` for a block without a rule here.
pub fn survives(block: &str, own: &dyn Fn(&str) -> Option<String>, pos: Pos, around: &dyn Around) -> Option<bool> {
    let dir = |key: &str| own(key).as_deref().and_then(Dir::from_name);
    let axis = || own("axis").as_deref().and_then(Axis::from_name);
    let behind = |facing: Dir| beside(pos, facing.opposite());
    let is = |at: Pos, wanted: &str| around.block(at).as_deref() == Some(wanted);
    if is_face_attached(block) {
        return Some(is_held(block, connected(&own("face")?, dir("facing")?), pos, around));
    }
    if block.ends_with("_valve_handle") || block == "create:hand_crank" {
        // `HandCrankBlock.canSurvive`.
        let support = behind(dir("facing")?);
        return Some(around.block(support).is_none() || !around.collision(support).is_empty());
    }
    Some(match block {
        // `MetalLadderBlock.canSurvive`: a wall, or it hangs from the same ladder above.
        _ if is_metal_ladder(block) => {
            let facing = dir("facing")?;
            let (support, above) = (behind(facing), beside(pos, Dir::Up));
            around.block(support).is_none()
                || around.sturdy(support, facing)
                || (is(above, block) && around.property(above, "facing").as_deref() == Some(facing.name()))
        }
        "create:redstone_link" => {
            let support = behind(dir("facing")?);
            around.block(support).is_none() || !around.replaceable(support)
        }
        // `AttachedActorBlock.canSurvive`: `BlockHelper.hasBlockSolidSide`. (The Roller goes anywhere.)
        "create:mechanical_harvester" | "create:mechanical_plough" => {
            let facing = dir("facing")?;
            let support = behind(facing);
            around.block(support).is_none() || (!around.leaves(support) && is_face_full(&around.collision(support), facing))
        }
        // `NozzleBlock.canSurvive`: a fan whose air leaves on this side.
        "create:nozzle" => {
            let facing = dir("facing")?;
            let fan = behind(facing);
            around.block(fan).is_none()
                || (is(fan, "create:encased_fan") && around.property(fan, "facing").as_deref() == Some(facing.name()))
        }
        // `ChuteBlock.canSurvive`: not under a diagonal chute.
        "create:chute" => {
            let above = beside(pos, Dir::Up);
            !is(above, "create:chute") || around.property(above, "facing").as_deref() == Some("down")
        }
        // `AbstractFunnelBlock.canSurvive`: not against another funnel.
        _ if is_funnel(block) => !funnel_at(behind(dir("facing")?), around),
        // `BasinBlock`, `MechanicalMixerBlock`, `MechanicalPressBlock`: one block of air between them.
        "create:basin" => {
            let above = beside(pos, Dir::Up);
            !is(above, "create:mechanical_mixer") && !is(above, "create:mechanical_press")
        }
        "create:mechanical_mixer" | "create:mechanical_press" => !is(beside(pos, Dir::Down), "create:basin"),
        // `GantryCarriageBlock.canSurvive`.
        "create:gantry_carriage" => {
            let facing = dir("facing")?;
            let shaft = behind(facing);
            around.block(shaft).is_none()
                || (is(shaft, "create:gantry_shaft")
                    && around
                        .property(shaft, "facing")
                        .as_deref()
                        .and_then(Dir::from_name)
                        .is_some_and(|along| along.axis() != facing.axis()))
        }
        // `CrushingWheelBlock`, `WaterWheelBlock`: another wheel only end to end, along the same axis.
        "create:crushing_wheel" | "create:water_wheel" => {
            let axis = axis()?;
            Dir::ALL.into_iter().all(|side| {
                let at = beside(pos, side);
                if block == "create:crushing_wheel" && side.axis() != axis && is(at, "create:crushing_wheel_controller") {
                    return false;
                }
                !is(at, block) || (side.axis() == axis && around.property(at, "axis").as_deref() == Some(axis.name()))
            })
        }
        // `TrackBlock.canSurvive`.
        "create:track" => !is(beside(pos, Dir::Down), block),
        _ => {
            let piece = Piece::of_block(block).filter(|piece| piece.is_small_cog() || piece.is_large_cog())?;
            is_valid_cogwheel_position(piece.is_large_cog(), &Cogs(around), pos, axis()?)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_metal_ladder_hangs_from_the_one_above() {
        let own = |key: &str| (key == "facing").then(|| "south".to_owned());
        let survives = |blocks: &Blocks| survives("create:brass_ladder", &own, HERE, blocks);
        assert_eq!(survives(&Blocks::default()), Some(false));
        assert_eq!(survives(&Blocks::default().with([0, 0, -1], "minecraft:stone", &[])), Some(true));
        let hung = |block, facing| survives(&Blocks::default().with([0, 1, 0], block, &[("facing", facing)]));
        assert_eq!(hung("create:brass_ladder", "south"), Some(true));
        assert_eq!(hung("create:brass_ladder", "north"), Some(false));
        assert_eq!(hung("create:copper_ladder", "south"), Some(false));
    }

    const HERE: Pos = [0, 0, 0];
    const FULL: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

    /// Blocks by place; everything else is air. Glass is a full block, a torch has no collision, a slab is the lower half.
    #[derive(Default)]
    struct Blocks(HashMap<Pos, (&'static str, Vec<(&'static str, &'static str)>)>);

    impl Blocks {
        fn with(mut self, pos: Pos, block: &'static str, properties: &[(&'static str, &'static str)]) -> Self {
            self.0.insert(pos, (block, properties.to_vec()));
            self
        }
    }

    impl Around for Blocks {
        fn block(&self, pos: Pos) -> Option<String> {
            let block = self.0.get(&pos).map_or("minecraft:air", |b| b.0);
            (block != "unloaded").then(|| block.to_owned())
        }
        fn property(&self, pos: Pos, key: &str) -> Option<String> {
            self.0.get(&pos)?.1.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned())
        }
        fn replaceable(&self, pos: Pos) -> bool {
            matches!(self.block(pos).as_deref(), Some("minecraft:air" | "minecraft:water"))
        }
        fn collision(&self, pos: Pos) -> Vec<[f64; 6]> {
            match self.block(pos).as_deref() {
                Some("minecraft:air" | "minecraft:water" | "minecraft:torch") | None => Vec::new(),
                Some("slab") => vec![[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]],
                Some(_) => vec![FULL],
            }
        }
        fn sturdy(&self, pos: Pos, face: Dir) -> bool {
            is_face_full(&self.collision(pos), face)
        }
        fn leaves(&self, pos: Pos) -> bool {
            self.block(pos).as_deref() == Some("leaves")
        }
    }

    fn stays(block: &str, own: &[(&str, &str)], blocks: &Blocks) -> Option<bool> {
        let own = |key: &str| own.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned());
        survives(block, &own, HERE, blocks)
    }

    const EAST_WALL: [(&str, &str); 2] = [("face", "wall"), ("facing", "east")];
    const WEST: Pos = [-1, 0, 0];

    #[test]
    fn what_hangs_on_a_wall_needs_its_wall() {
        let on = |block| Blocks::default().with(WEST, block, &[]);
        for block in ["create:clipboard", "create:factory_gauge", "create:placard", "create:analog_lever"] {
            assert_eq!(stays(block, &EAST_WALL, &on("minecraft:glass")), Some(true), "{block}");
            assert_eq!(stays(block, &EAST_WALL, &on("minecraft:air")), Some(false), "{block}");
            // A neighbour that can't be read breaks nothing.
            assert_eq!(stays(block, &EAST_WALL, &on("unloaded")), Some(true), "{block}");
            assert!(falls(block));
        }
        // A torch can't be replaced but nothing collides with it; half a wall isn't a full side.
        assert_eq!(stays("create:clipboard", &EAST_WALL, &on("minecraft:torch")), Some(true));
        assert_eq!(stays("create:factory_gauge", &EAST_WALL, &on("minecraft:torch")), Some(false));
        assert_eq!(stays("create:factory_gauge", &EAST_WALL, &on("slab")), Some(true));
        assert_eq!(stays("create:analog_lever", &EAST_WALL, &on("slab")), Some(false));
        // These two stay anywhere.
        assert_eq!(stays("create:stock_link", &EAST_WALL, &on("minecraft:air")), Some(true));
        assert_eq!(stays("create:smart_fluid_pipe", &EAST_WALL, &on("minecraft:air")), Some(true));
        assert!(!falls("create:stock_link"));
    }

    #[test]
    fn a_floor_and_a_ceiling_hold_too() {
        let floor = Blocks::default().with([0, -1, 0], "minecraft:stone", &[]);
        let ceiling = Blocks::default().with([0, 1, 0], "minecraft:stone", &[]);
        assert_eq!(stays("create:clipboard", &[("face", "floor"), ("facing", "east")], &floor), Some(true));
        assert_eq!(stays("create:clipboard", &[("face", "ceiling"), ("facing", "east")], &floor), Some(false));
        assert_eq!(stays("create:clipboard", &[("face", "ceiling"), ("facing", "east")], &ceiling), Some(true));
    }

    #[test]
    fn the_clicked_block_comes_before_the_way_the_player_looks() {
        let floor = Blocks::default().with([0, -1, 0], "minecraft:stone", &[]);
        // Looking nearly level to the south at the top of a block.
        let order = looking_order(0.0, 20.0, Dir::Up, false);
        assert_eq!(order[..2], [Dir::Down, Dir::South]);
        let place = |block, order| attached_placement(block, order, Dir::South, HERE, &floor);
        assert_eq!(place("create:factory_gauge", order), Some(("floor", Dir::North)));
        assert_eq!(place("create:clipboard", order), Some(("floor", Dir::North)));
        assert_eq!(place("create:analog_lever", order), Some(("floor", Dir::South)));
        assert_eq!(place("create:stock_link", order), Some(("floor", Dir::South)));
        // In place of tall grass it is the look that counts, as far as there is something to hold it.
        let order = looking_order(0.0, 20.0, Dir::Up, true);
        assert_eq!(place("create:stock_link", order), Some(("wall", Dir::North)));
        assert_eq!(place("create:clipboard", order), Some(("floor", Dir::North)));
        // Nothing around: only what stays anywhere can be put down.
        let nothing = Blocks::default();
        assert_eq!(attached_placement("create:clipboard", order, Dir::South, HERE, &nothing), None);
        // On a ceiling the clipboard and the link turn round, the gauge doesn't.
        let ceiling = Blocks::default().with([0, 1, 0], "minecraft:stone", &[]);
        let order = looking_order(0.0, -20.0, Dir::Down, false);
        for (block, facing) in
            [("create:clipboard", Dir::North), ("create:stock_link", Dir::North), ("create:factory_gauge", Dir::South)]
        {
            assert_eq!(attached_placement(block, order, Dir::South, HERE, &ceiling), Some(("ceiling", facing)), "{block}");
        }
    }

    #[test]
    fn a_funnel_and_a_tool_go_by_the_click() {
        // Clicking the top of a chest while looking nearly level: upright.
        let order = looking_order(0.0, 20.0, Dir::Up, false);
        assert_eq!(funnel_placement(order, HERE, &Blocks::default()), Some(Dir::Up));
        // On top of another funnel: the next way the player looks, facing back at them.
        let funnel = Blocks::default().with([0, -1, 0], "create:brass_funnel", &[("facing", "up")]);
        assert_eq!(funnel_placement(order, HERE, &funnel), Some(Dir::North));

        let row = Blocks::default().with(WEST, "create:mechanical_plough", &[("facing", "south")]);
        assert_eq!(tool_placement(Dir::East, Dir::West, HERE, &row), Dir::South, "beside another tool");
        assert_eq!(tool_placement(Dir::East, Dir::West, HERE, &Blocks::default()), Dir::East, "on a wall");
        assert_eq!(tool_placement(Dir::Up, Dir::West, HERE, &row), Dir::East, "on a floor");
    }

    #[test]
    fn a_face_is_full_when_boxes_cover_it() {
        assert!(is_face_full(&[FULL], Dir::North));
        assert!(!is_face_full(&[], Dir::North));
        let halves = [[0.0, 0.0, 0.0, 1.0, 0.5, 1.0], [0.0, 0.5, 0.0, 1.0, 1.0, 0.5]];
        // Stairs: full to the north and below, not to the south or the east.
        assert!(is_face_full(&halves, Dir::North));
        assert!(is_face_full(&halves, Dir::Down));
        assert!(!is_face_full(&halves, Dir::South));
        assert!(!is_face_full(&halves, Dir::East));
    }

    #[test]
    fn tools_need_a_solid_side_that_is_no_leaf() {
        let own = [("facing", "east")];
        let on = |block| Blocks::default().with(WEST, block, &[]);
        assert_eq!(stays("create:mechanical_harvester", &own, &on("minecraft:stone")), Some(true));
        assert_eq!(stays("create:mechanical_plough", &own, &on("slab")), Some(false));
        assert_eq!(stays("create:mechanical_plough", &own, &on("leaves")), Some(false));
        assert_eq!(stays("create:hand_crank", &own, &on("slab")), Some(true));
        assert_eq!(stays("create:red_valve_handle", &own, &on("minecraft:torch")), Some(false));
        assert_eq!(stays("create:redstone_link", &own, &on("minecraft:torch")), Some(true));
        assert_eq!(stays("create:mechanical_roller", &own, &on("minecraft:air")), None);
    }

    #[test]
    fn machines_that_cannot_touch_are_refused() {
        let above = |block, properties| Blocks::default().with([0, 1, 0], block, properties);
        let below = |block| Blocks::default().with([0, -1, 0], block, &[]);
        assert_eq!(stays("create:basin", &[], &above("create:mechanical_mixer", &[])), Some(false));
        assert_eq!(stays("create:basin", &[], &above("minecraft:stone", &[])), Some(true));
        assert_eq!(stays("create:mechanical_press", &[], &below("create:basin")), Some(false));
        assert_eq!(stays("create:mechanical_press", &[], &below("create:depot")), Some(true));
        assert_eq!(stays("create:chute", &[], &above("create:chute", &[("facing", "north")])), Some(false));
        assert_eq!(stays("create:chute", &[], &above("create:chute", &[("facing", "down")])), Some(true));
        assert_eq!(stays("create:chute", &[], &above("create:smart_chute", &[])), Some(true));
        assert_eq!(stays("create:track", &[], &below("create:track")), Some(false));
        let funnel = Blocks::default().with(WEST, "create:brass_belt_funnel", &[]);
        assert_eq!(stays("create:andesite_funnel", &[("facing", "east")], &funnel), Some(false));
        assert_eq!(stays("create:andesite_funnel", &[("facing", "up")], &funnel), Some(true));
    }

    #[test]
    fn a_nozzle_needs_its_fan_and_a_carriage_its_shaft() {
        let fan = |facing| Blocks::default().with(WEST, "create:encased_fan", &[("facing", facing)]);
        assert_eq!(stays("create:nozzle", &[("facing", "east")], &fan("east")), Some(true));
        assert_eq!(stays("create:nozzle", &[("facing", "east")], &fan("west")), Some(false));
        assert_eq!(stays("create:nozzle", &[("facing", "up")], &fan("east")), Some(false));
        let shaft = |facing| Blocks::default().with(WEST, "create:gantry_shaft", &[("facing", facing)]);
        assert_eq!(stays("create:gantry_carriage", &[("facing", "east")], &shaft("up")), Some(true));
        assert_eq!(stays("create:gantry_carriage", &[("facing", "east")], &shaft("west")), Some(false));
        assert_eq!(stays("create:gantry_carriage", &[("facing", "east")], &Blocks::default()), Some(false));
    }

    #[test]
    fn wheels_and_cogwheels_keep_their_distance() {
        let x = [("axis", "x")];
        for wheel in ["create:water_wheel", "create:crushing_wheel"] {
            let beside = |pos, axis| Blocks::default().with(pos, wheel, &[("axis", axis)]);
            assert_eq!(stays(wheel, &x, &beside(WEST, "x")), Some(true), "end to end");
            assert_eq!(stays(wheel, &x, &beside(WEST, "z")), Some(false));
            assert_eq!(stays(wheel, &x, &beside([0, 1, 0], "x")), Some(false), "rim to rim");
            assert_eq!(stays(wheel, &x, &beside([0, 2, 0], "x")), Some(true));
        }
        let crushing = Blocks::default().with([0, 1, 0], "create:crushing_wheel_controller", &[]);
        assert_eq!(stays("create:crushing_wheel", &x, &crushing), Some(false));
        assert_eq!(stays("create:water_wheel", &x, &crushing), Some(true));
        let cog = |block| Blocks::default().with([0, 1, 0], block, &x);
        assert_eq!(stays("create:cogwheel", &x, &cog("create:cogwheel")), Some(true));
        assert_eq!(stays("create:cogwheel", &x, &cog("create:large_cogwheel")), Some(false));
        assert_eq!(stays("create:large_cogwheel", &x, &cog("create:cogwheel")), Some(false));
        assert_eq!(stays("create:large_cogwheel", &x, &cog("create:brass_encased_large_cogwheel")), Some(false));
        assert_eq!(stays("create:shaft", &x, &cog("create:large_cogwheel")), None);
    }
}
