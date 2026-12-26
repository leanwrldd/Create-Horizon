//! What Create's own blocks do when a schematic or a structure is turned or mirrored, past their `facing`, `axis` and sides
//! (`Block.rotate`, `Block.mirror` and `TransformableBlock.transform` of its blocks): tracks, belts, chassis, chain drives, encased
//! cogwheels, saws, the machines with a shaft across their facing, girders, controller rails and tank windows. No game types.
//!
//! Everything is worked out from where a direction goes ([`finish`]'s `to`), so one table serves every turn, about any axis, and
//! both mirrors.
//!
//! Known differences from Create, for the README:
//! - A girder turned a quarter swaps its two arms (Create sets `z` from `z`, which loses one).
//! - A belt's start stays its start (see [`belt_slope::moved`]).

use crate::rules::contraption::{State, axis_positive};
use crate::rules::{belt_slope, chassis};
use crate::{Axis, Dir};

/// Puts right in `after`, which is `before` with its common properties already moved, what is Create's own. `to` is where each
/// direction goes.
pub fn finish(before: &State, after: &mut State, to: &dyn Fn(Dir) -> Dir) {
    if !before.name.starts_with("create:") {
        return;
    }
    let upright = to(Dir::Up) == Dir::Up;
    let path = before.path();
    match path {
        "belt" => {
            if let Some((facing, slope)) =
                belt_slope::shape(before).and_then(|(facing, slope)| belt_slope::moved(facing, slope, to))
            {
                after.set("facing", facing.name());
                after.set("slope", slope.name());
            } else if let Some(facing) = before.get("facing") {
                after.set("facing", facing);
            }
        }
        "track" if upright => {
            if let Some(shape) = before.get("shape").and_then(|shape| track_shape(shape, to)) {
                after.set("shape", shape);
            }
        }
        "encased_chain_drive" | "adjustable_chain_gearshift" => chain_drive(before, after, to),
        "metal_girder" if upright => {
            if to(Dir::East).axis() == Axis::Z {
                for (from, into) in [("x", "z"), ("z", "x")] {
                    if let Some(value) = before.get(from) {
                        after.set(into, value);
                    }
                }
            }
        }
        "fluid_tank" | "creative_fluid_tank" if upright => tank(before, after, to),
        "fluid_pipe" | "encased_fluid_pipe" => {
            for side in Dir::ALL {
                if let Some(value) = before.get(side.name()) {
                    after.set(to(side).name(), value);
                }
            }
        }
        "controller_rail" if upright => controller_rail(before, after, to),
        "cart_assembler" if upright => controller_rail(before, after, to),
        _ if chassis::is_chassis(&before.name) => *after = chassis::moved(before, to),
        _ => {}
    }
    // `EncasedCogwheelBlock.swapShafts`: the top is the positive end of the axis.
    if before.has("top_shaft")
        && let Some(axis) = before.get("axis").and_then(Axis::from_name)
        && to(axis_positive(axis)).sign() < 0
        && let (Some(top), Some(bottom)) = (before.get("top_shaft"), before.get("bottom_shaft"))
    {
        after.set("top_shaft", bottom);
        after.set("bottom_shaft", top);
    }
    // `DirectionalAxisKineticBlock` and the brackets: which of the two axes across the facing the shaft lies on.
    if before.has("axis_along_first")
        && let (Some(facing), Some(now)) = (before.dir("facing"), after.dir("facing"))
    {
        let first = before.flag("axis_along_first");
        let along = across(facing.axis(), first);
        let moved = to(axis_positive(along));
        set_flag(after, "axis_along_first", across(now.axis(), true) == moved.axis());
        // `SawBlock`: an upright saw's `flipped` is the way along that axis.
        if before.has("flipped") && facing.axis() == Axis::Y && now.axis() == Axis::Y && moved.sign() < 0 {
            set_flag(after, "flipped", !before.flag("flipped"));
        }
    }
}

fn set_flag(state: &mut State, key: &str, value: bool) {
    state.set(key, if value { "true" } else { "false" });
}

/// The first or the second of the two axes across `axis` (`DirectionalAxisKineticBlock.getRotationAxis`,
/// `ChainDriveBlock.getConnectionAxis`).
fn across(axis: Axis, first: bool) -> Axis {
    match (axis, first) {
        (Axis::X, true) | (Axis::Z, false) => Axis::Y,
        (Axis::X, false) | (Axis::Y, false) => Axis::Z,
        (Axis::Y | Axis::Z, true) => Axis::X,
    }
}

/// `ChainDriveBlock.rotate` and `mirror`: `part` counts along the positive way of the chain.
fn chain_drive(before: &State, after: &mut State, to: &dyn Fn(Dir) -> Dir) {
    let Some(axis) = before.get("axis").and_then(Axis::from_name) else { return };
    // `getConnectionAxis`.
    let first = before.flag("axis_along_first");
    let chain = match axis {
        Axis::X => if first { Axis::Y } else { Axis::Z },
        Axis::Y => if first { Axis::X } else { Axis::Z },
        Axis::Z => if first { Axis::X } else { Axis::Y },
    };
    let now = to(axis_positive(axis)).axis();
    let run = to(axis_positive(chain));
    after.set("axis", now.name());
    set_flag(after, "axis_along_first", across(now, true) == run.axis());
    if run.sign() < 0 {
        match before.get("part") {
            Some("start") => after.set("part", "end"),
            Some("end") => after.set("part", "start"),
            _ => {}
        }
    }
}

/// `FluidTankBlock.rotate` and `mirror`: a corner window goes to the corner its two sides go to.
fn tank(before: &State, after: &mut State, to: &dyn Fn(Dir) -> Dir) {
    let corner = match before.get("shape") {
        Some("window_nw") => Some([Dir::North, Dir::West]),
        Some("window_ne") => Some([Dir::North, Dir::East]),
        Some("window_sw") => Some([Dir::South, Dir::West]),
        Some("window_se") => Some([Dir::South, Dir::East]),
        _ => None,
    };
    if let Some(sides) = corner {
        let sides = sides.map(to);
        let (north, west) = (sides.contains(&Dir::North), sides.contains(&Dir::West));
        after.set(
            "shape",
            match (north, west) {
                (true, true) => "window_nw",
                (true, false) => "window_ne",
                (false, true) => "window_sw",
                (false, false) => "window_se",
            },
        );
    }
    for side in [Dir::North, Dir::East, Dir::South, Dir::West] {
        if let Some(joined) = before.get(&format!("joined_{}", side.name())) {
            after.set(&format!("joined_{}", to(side).name()), joined);
        }
    }
}

/// `ControllerRailBlock.getPointingTowards`.
fn rail_points(shape: &str) -> Dir {
    match shape {
        "ascending_west" | "east_west" => Dir::West,
        "ascending_east" => Dir::East,
        "ascending_south" => Dir::South,
        _ => Dir::North,
    }
}

/// `ControllerRailBlock.isReversedSlope`.
fn reversed_slope(shape: &str) -> bool {
    matches!(shape, "ascending_south" | "ascending_east")
}

/// `ControllerRailBlock.rotate` and `mirror`, and the Cart Assembler's, which asks a controller rail: `backwards` so that the rail
/// still sends a cart the same way.
fn controller_rail(before: &State, after: &mut State, to: &dyn Fn(Dir) -> Dir) {
    let (Some(old), Some(new)) = (before.get("shape"), after.get("shape").map(str::to_owned)) else { return };
    let away = before.flag("backwards") != reversed_slope(old);
    let points = rail_points(old);
    let sends = to(if away { points.opposite() } else { points });
    set_flag(after, "backwards", (rail_points(&new) != sends) != reversed_slope(&new));
}

/// `TrackShape.rotate` and `mirror`: a crossing has two of the four ways a flat track can run. A portal's track stays as it is.
fn track_shape(shape: &str, to: &dyn Fn(Dir) -> Dir) -> Option<&'static str> {
    if let Some(up) = match shape {
        "an" => Some(Dir::North),
        "as" => Some(Dir::South),
        "ae" => Some(Dir::East),
        "aw" => Some(Dir::West),
        _ => None,
    } {
        return Some(match to(up) {
            Dir::North => "an",
            Dir::South => "as",
            Dir::East => "ae",
            _ => "aw",
        });
    }
    // The ways: along x, along z, south-east and south-west.
    let run = |way: [i32; 2]| {
        let (x, z) = (to(Dir::East).normal(), to(Dir::South).normal());
        let [a, b] = [way[0] * x[0] + way[1] * z[0], way[0] * x[2] + way[1] * z[2]];
        match (a, b) {
            (_, 0) => 1,
            (0, _) => 2,
            _ if a == b => 4,
            _ => 8,
        }
    };
    const WAYS: [[i32; 2]; 4] = [[1, 0], [0, 1], [1, 1], [-1, 1]];
    const SHAPES: [(&str, i32); 10] = [
        ("xo", 1),
        ("zo", 2),
        ("pd", 4),
        ("nd", 8),
        ("cr_o", 3),
        ("cr_d", 12),
        ("cr_pdx", 5),
        ("cr_pdz", 6),
        ("cr_ndx", 9),
        ("cr_ndz", 10),
    ];
    let ways = SHAPES.iter().find(|(name, _)| *name == shape)?.1;
    let moved = (0..4).filter(|i| ways >> i & 1 == 1).fold(0, |all, i| all | run(WAYS[i]));
    SHAPES.iter().find(|(_, ways)| *ways == moved).map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::contraption::{rotate_dir, rotate_state};
    use crate::rules::schematic_transform::{Mirror, Rotation, transform_state};

    fn after(text: &str, mirror: Mirror, rotation: Rotation) -> State {
        transform_state(&State::parse(text), mirror, rotation)
    }

    fn turned(text: &str, rotation: Rotation) -> State {
        after(text, Mirror::None, rotation)
    }

    fn mirrored(text: &str, mirror: Mirror) -> State {
        after(text, mirror, Rotation::None)
    }

    /// `TrackShape`'s three tables.
    #[test]
    fn tracks_turn_and_mirror_as_create_s_tables_say() {
        let track = |shape: &str| format!("create:track[shape={shape},turn=false]");
        let clockwise = [
            ("pd", "nd"), ("nd", "pd"), ("xo", "zo"), ("zo", "xo"), ("ae", "as"), ("as", "aw"), ("aw", "an"), ("an", "ae"),
            ("cr_pdx", "cr_ndz"), ("cr_ndx", "cr_pdz"), ("cr_pdz", "cr_ndx"), ("cr_ndz", "cr_pdx"), ("cr_o", "cr_o"),
            ("cr_d", "cr_d"), ("none", "none"), ("tn", "tn"),
        ];
        for (from, to) in clockwise {
            assert_eq!(turned(&track(from), Rotation::Clockwise90).get("shape"), Some(to), "{from}");
        }
        let both = [("pd", "nd"), ("nd", "pd"), ("cr_pdx", "cr_ndx"), ("cr_ndz", "cr_pdz"), ("xo", "xo"), ("zo", "zo")];
        for mirror in [Mirror::LeftRight, Mirror::FrontBack] {
            for (from, to) in both {
                assert_eq!(mirrored(&track(from), mirror).get("shape"), Some(to), "{from}");
            }
        }
        assert_eq!(mirrored(&track("an"), Mirror::LeftRight).get("shape"), Some("as"));
        assert_eq!(mirrored(&track("an"), Mirror::FrontBack).get("shape"), Some("an"));
        assert_eq!(mirrored(&track("ae"), Mirror::FrontBack).get("shape"), Some("aw"));
    }

    #[test]
    fn a_chain_drive_keeps_its_ends() {
        let drive = "create:encased_chain_drive[axis=y,axis_along_first=true,part=start]";
        let south = turned(drive, Rotation::Clockwise90);
        assert_eq!((south.get("axis_along_first"), south.get("part")), (Some("false"), Some("start")));
        assert_eq!(turned(drive, Rotation::Clockwise180).get("part"), Some("end"));
        assert_eq!(mirrored(drive, Mirror::FrontBack).get("part"), Some("end"));
        assert_eq!(mirrored(drive, Mirror::LeftRight).get("part"), Some("start"));
        // Upright, between two shafts along x: the chain still runs up.
        let up = turned("create:encased_chain_drive[axis=x,axis_along_first=true,part=start]", Rotation::Clockwise90);
        assert_eq!((up.get("axis"), up.get("axis_along_first"), up.get("part")), (Some("z"), Some("false"), Some("start")));
        // On a structure that is turned over.
        let over = rotate_state(&State::parse("create:encased_chain_drive[axis=x,axis_along_first=true,part=start]"), Axis::X, 2);
        assert_eq!((over.get("axis"), over.get("part")), (Some("x"), Some("end")));
    }

    #[test]
    fn an_encased_cogwheel_keeps_its_shaft_on_the_same_end() {
        let cog = |axis: &str| format!("create:andesite_encased_cogwheel[axis={axis},top_shaft=true,bottom_shaft=false]");
        // `swapShaftsForRotation`: about y, z swaps clockwise and x counterclockwise.
        assert_eq!(turned(&cog("z"), Rotation::Clockwise90).get("top_shaft"), Some("false"));
        assert_eq!(turned(&cog("x"), Rotation::Clockwise90).get("top_shaft"), Some("true"));
        assert_eq!(turned(&cog("x"), Rotation::Counterclockwise90).get("bottom_shaft"), Some("true"));
        assert_eq!(turned(&cog("x"), Rotation::Clockwise180).get("top_shaft"), Some("false"));
        assert_eq!(turned(&cog("y"), Rotation::Clockwise180).get("top_shaft"), Some("true"));
        assert_eq!(mirrored(&cog("x"), Mirror::FrontBack).get("top_shaft"), Some("false"));
        assert_eq!(mirrored(&cog("x"), Mirror::LeftRight).get("top_shaft"), Some("true"));
    }

    #[test]
    fn an_upright_saw_flips_and_a_shaft_across_the_facing_follows() {
        let saw = |along: bool| format!("create:mechanical_saw[facing=up,axis_along_first={along},flipped=false]");
        let flipped = |state: State| state.flag("flipped");
        assert!(!flipped(turned(&saw(true), Rotation::Clockwise90)));
        assert!(flipped(turned(&saw(false), Rotation::Clockwise90)));
        assert!(flipped(turned(&saw(true), Rotation::Counterclockwise90)));
        assert!(flipped(turned(&saw(true), Rotation::Clockwise180)));
        assert!(flipped(mirrored(&saw(true), Mirror::FrontBack)));
        assert!(!flipped(mirrored(&saw(true), Mirror::LeftRight)));
        assert!(flipped(mirrored(&saw(false), Mirror::LeftRight)));
        assert!(!turned(&saw(true), Rotation::Clockwise90).flag("axis_along_first"));
        // About the axis it faces along the shaft moves to the other axis; about the shaft it stays.
        let deployer = State::parse("create:deployer[facing=east,axis_along_first=true]");
        let rolled = rotate_state(&deployer, Axis::X, 1);
        assert_eq!((rolled.get("facing"), rolled.flag("axis_along_first")), (Some("east"), false));
        let tipped = rotate_state(&State::parse("create:deployer[facing=south,axis_along_first=true]"), Axis::X, 1);
        assert_eq!(tipped.dir("facing").map(Dir::axis), Some(Axis::Y));
        assert!(tipped.flag("axis_along_first"));
    }

    #[test]
    fn a_controller_rail_sends_carts_the_same_way() {
        let rail = |shape: &str, backwards: bool| format!("create:controller_rail[shape={shape},backwards={backwards},power=0]");
        let is = |state: State, shape: &str, backwards: bool| {
            assert_eq!((state.get("shape"), state.flag("backwards")), (Some(shape), backwards));
        };
        is(turned(&rail("north_south", false), Rotation::Clockwise90), "east_west", true);
        is(turned(&rail("north_south", false), Rotation::Counterclockwise90), "east_west", false);
        is(turned(&rail("north_south", false), Rotation::Clockwise180), "north_south", true);
        is(turned(&rail("ascending_north", false), Rotation::Clockwise180), "ascending_south", true);
        is(mirrored(&rail("north_south", false), Mirror::LeftRight), "north_south", true);
        is(mirrored(&rail("east_west", false), Mirror::LeftRight), "east_west", false);
        is(mirrored(&rail("east_west", true), Mirror::FrontBack), "east_west", false);
    }

    #[test]
    fn chassis_girders_tanks_and_belts() {
        let chassis = "create:linear_chassis[axis=x,sticky_top=true,sticky_bottom=false]";
        assert_eq!(mirrored(chassis, Mirror::FrontBack).get("sticky_bottom"), Some("true"));
        assert_eq!(mirrored(chassis, Mirror::LeftRight).get("sticky_top"), Some("true"));
        let around = turned(chassis, Rotation::Clockwise180);
        assert_eq!((around.get("sticky_top"), around.get("sticky_bottom")), (Some("false"), Some("true")));
        let girder = turned("create:metal_girder[axis=y,x=true,z=false,top=false,bottom=false]", Rotation::Clockwise90);
        assert_eq!((girder.get("x"), girder.get("z")), (Some("false"), Some("true")));
        let tank = "create:fluid_tank[shape=window_ne,joined_north=false,joined_east=false,joined_south=true,joined_west=true]";
        let quarter = turned(tank, Rotation::Clockwise90);
        assert_eq!(quarter.get("shape"), Some("window_se"));
        assert_eq!((quarter.get("joined_north"), quarter.get("joined_east")), (Some("true"), Some("false")));
        assert_eq!(mirrored(tank, Mirror::FrontBack).get("shape"), Some("window_nw"));
        assert_eq!(mirrored(tank, Mirror::LeftRight).get("shape"), Some("window_se"));
        // A vertical belt that runs up still runs up, whichever way it is turned.
        let belt = turned("create:belt[facing=south,slope=vertical,part=start,casing=false]", Rotation::Clockwise90);
        assert_eq!((belt.get("facing"), belt.get("part")), (Some("east"), Some("start")));
        assert_eq!(mirrored("create:belt[facing=south,slope=vertical,part=start]", Mirror::LeftRight).get("facing"), Some("south"));
        assert_eq!(mirrored("create:belt[facing=south,slope=upward,part=start]", Mirror::LeftRight).get("facing"), Some("north"));
    }

    #[test]
    fn a_pipe_on_a_structure_turned_over_keeps_its_openings() {
        let pipe = State::parse("create:fluid_pipe[down=false,east=true,north=false,south=false,up=true,west=false]");
        for (axis, quarters) in [(Axis::X, 1), (Axis::Z, 1), (Axis::Z, 2), (Axis::Y, 3)] {
            let now = rotate_state(&pipe, axis, quarters);
            for side in Dir::ALL {
                assert_eq!(now.flag(rotate_dir(side, axis, quarters).name()), pipe.flag(side.name()), "{axis:?} {side:?}");
            }
        }
    }

    /// Four quarter turns, and a mirror twice, change nothing; a schematic turned three quarters clockwise is a structure turned one.
    #[test]
    fn turns_undo_themselves_and_agree_with_a_structure_s() {
        for text in [
            "create:track[shape=cr_pdz,turn=false]",
            "create:encased_chain_drive[axis=z,axis_along_first=true,part=end]",
            "create:brass_encased_large_cogwheel[axis=z,top_shaft=true,bottom_shaft=false]",
            "create:mechanical_saw[facing=down,axis_along_first=false,flipped=true]",
            "create:controller_rail[shape=ascending_east,backwards=true,power=3]",
            "create:radial_chassis[axis=z,sticky_east=true,sticky_north=false,sticky_south=true,sticky_west=false]",
            "create:metal_girder[axis=x,bottom=true,top=false,x=true,z=false]",
            "create:belt[casing=true,facing=west,part=end,slope=downward]",
            "create:fluid_tank[bottom=true,joined_east=true,joined_north=false,joined_south=false,joined_west=true,shape=window_sw,top=false]",
        ] {
            let state = State::parse(text);
            let mut around = state.clone();
            for _ in 0..4 {
                around = transform_state(&around, Mirror::None, Rotation::Clockwise90);
            }
            assert_eq!(around, state, "{text}");
            for mirror in [Mirror::LeftRight, Mirror::FrontBack] {
                assert_eq!(mirrored(&mirrored(text, mirror).text(), mirror), state, "{text}");
            }
            for quarters in 1..4 {
                let schematic = transform_state(&state, Mirror::None, Rotation::from_quarters(4 - quarters));
                assert_eq!(rotate_state(&state, Axis::Y, quarters), schematic, "{text} {quarters}");
            }
        }
    }
}
