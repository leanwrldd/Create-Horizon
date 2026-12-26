//! `IPlacementHelper` for the blocks that aren't shafts or cogwheels (those are `cog_placement.rs`): a block clicked with its
//! own item puts the next one beside it, turned the same way, and the spot is shown while the item is held.
//!
//! Three kinds of helper cover them all: beside (`orderedByDistanceExceptAxis`: Drill, Saw, Deployer, sails, Display Board,
//! Copycat Panel, table cloths), at the end of a line (`PoleHelper`: Roller, Gantry Shaft, Piston Extension Pole, Copycat
//! Step) and one of their own (Metal Ladders, the large cogwheel on a Rotation Speed Controller). The Metal Girder and the
//! Steam Engine place through their own modules; here is only where their preview goes.
//!
//! A sneaking player's item never reaches the block, so nothing answers one. No game types: the glue reads the world.

use super::cog_placement::{self as cogs, Click, EXTENDO_RANGE_BONUS, PLACEMENT_ASSIST_RANGE, ordered_by_distance};
use super::contraption::State;
use super::{girder, steam_engine};
use crate::{Axis, Dir, Pos};

/// The world as these helpers read it.
pub trait World: cogs::World {
    /// The block at `pos` with its properties; `None` where nothing can be read.
    fn state(&self, pos: Pos) -> Option<State>;
    /// `LadderBlock.canAttachTo`: the block at `pos` has a full side at `face`.
    fn sturdy(&self, pos: Pos, face: Dir) -> bool;
}

/// What a click does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The held block goes there (`PlacementOffset.placeInWorld`).
    Place(Pos, State),
    /// Nothing is placed, and the click is used up (`useItemOn` answers SUCCESS either way).
    Taken,
    /// The click goes on as usual.
    Pass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    /// The nearest free side off the block's own axis.
    Beside,
    /// The same off the vertical axis (`TableClothBlock`).
    Around,
    /// The end of the line along the facing.
    Along,
    /// The end of the line across the facing (`FACING.getClockWise().getAxis()`).
    Across,
    Ladder,
    /// `SpeedControllerBlock`: the large cogwheel on top.
    Above,
}

struct Row {
    rule: Rule,
    /// The properties the new block takes from the clicked one.
    copies: &'static [&'static str],
    /// Whether the click is used up when there is no spot.
    taken: bool,
}

const WALL_LADDER: &str = "minecraft:ladder";

/// `MetalLadderBlock`.
pub fn is_metal_ladder(id: &str) -> bool {
    matches!(id, "create:andesite_ladder" | "create:brass_ladder" | "create:copper_ladder")
}

fn is_sail(id: &str) -> bool {
    id.starts_with("create:") && (id.ends_with("_sail") || id == "create:sail_frame")
}

fn is_cloth(id: &str) -> bool {
    id.starts_with("create:") && id.ends_with("_table_cloth")
}

/// `getItemPredicate` and `getStatePredicate` of every helper.
fn row(item: &str, block: &str) -> Option<Row> {
    let of = |rule, copies, taken| Some(Row { rule, copies, taken });
    match (item, block) {
        ("create:white_sail" | "create:sail_frame", _) if is_sail(block) => of(Rule::Beside, &["facing"], true),
        ("create:large_cogwheel", "create:rotation_speed_controller") => of(Rule::Above, &[], false),
        _ if is_cloth(item) && is_cloth(block) => of(Rule::Around, &[], true),
        _ if is_metal_ladder(item) && (is_metal_ladder(block) || block == WALL_LADDER) => of(Rule::Ladder, &["facing"], false),
        _ if item != block => None,
        ("create:mechanical_drill", _) => of(Rule::Beside, &["facing"], true),
        ("create:mechanical_saw", _) => of(Rule::Beside, &["facing", "axis_along_first", "flipped"], false),
        ("create:deployer", _) => of(Rule::Beside, &["facing", "axis_along_first"], false),
        ("create:display_board", _) => of(Rule::Beside, &["facing"], false),
        ("create:copycat_panel", _) => of(Rule::Beside, &["facing"], true),
        ("create:copycat_step", _) => of(Rule::Across, &["facing", "half"], false),
        ("create:mechanical_roller", _) => of(Rule::Across, &["facing"], true),
        ("create:gantry_shaft", _) => of(Rule::Along, &["facing", "powered"], false),
        ("create:piston_extension_pole", _) => of(Rule::Along, &["facing"], false),
        _ => None,
    }
}

fn step(pos: Pos, dir: Dir, by: i32) -> Pos {
    let n = dir.normal();
    std::array::from_fn(|i| pos[i] + n[i] * by)
}

fn range(click: &Click) -> i32 {
    PLACEMENT_ASSIST_RANGE + if click.extendo { EXTENDO_RANGE_BONUS } else { 0 }
}

/// How many cells from `pos` towards `dir` pass `test` before the first that doesn't.
fn run_length(pos: Pos, dir: Dir, world: &dyn World, test: &dyn Fn(&State) -> bool) -> i32 {
    let mut count = 0;
    while world.state(step(pos, dir, count + 1)).is_some_and(|state| test(&state)) {
        count += 1;
    }
    count
}

/// The axis a line of `state`s runs along.
fn line_axis(rule: Rule, state: &State) -> Option<Axis> {
    let facing = state.dir("facing")?;
    Some(if rule == Rule::Across { facing.clockwise_about(Axis::Y).axis() } else { facing.axis() })
}

/// `PoleHelper.getOffset`: past the end of the line of `block`s, the end nearest the click first.
fn pole(rule: Rule, block: &str, state: &State, click: &Click, world: &dyn World) -> Option<Pos> {
    let axis = line_axis(rule, state)?;
    ordered_by_distance(click.pos, click.hit, |dir| dir.axis() == axis).into_iter().find_map(|dir| {
        let poles = run_length(click.pos, dir, world, &|at| at.name == block && line_axis(rule, at) == Some(axis));
        let at = step(click.pos, dir, poles + 1);
        (poles < range(click) && world.cell(at).replaceable).then_some(at)
    })
}

/// `MetalLadderBlock.canSurvive`: a wall behind, or the same ladder above. (`standing.rs` asks it of one that is placed.)
fn ladder_survives(block: &str, facing: Dir, pos: Pos, world: &dyn World) -> bool {
    world.sturdy(step(pos, facing.opposite(), 1), facing)
        || (is_metal_ladder(block)
            && world.state(step(pos, Dir::Up, 1)).is_some_and(|above| above.name == block && above.dir("facing") == Some(facing)))
}

/// `MetalLadderBlock.PlacementHelper.getOffset`: the end of the ladder the player looks towards.
fn ladder(state: &State, click: &Click, pitch: f32, world: &dyn World) -> Option<Pos> {
    let dir = if pitch < 0.0 { Dir::Up } else { Dir::Down };
    let ladders = run_length(click.pos, dir, world, &|at| is_metal_ladder(&at.name) || at.name == WALL_LADDER);
    let at = step(click.pos, dir, ladders + 1);
    (ladders < range(click) && ladder_survives(&state.name, state.dir("facing")?, at, world) && world.cell(at).replaceable).then_some(at)
}

/// The spot and the state of the next `item` for the block `state` at `click.pos`.
fn find(row: &Row, item: &str, state: &State, click: &Click, pitch: f32, world: &dyn World) -> Option<(Pos, State)> {
    let beside = |axis: Axis| {
        let free = |dir: Dir| dir.axis() != axis && world.cell(step(click.pos, dir, 1)).replaceable;
        ordered_by_distance(click.pos, click.hit, free).first().map(|dir| step(click.pos, *dir, 1))
    };
    let mut placed = State::new(item);
    let pos = match row.rule {
        Rule::Beside => beside(state.dir("facing")?.axis())?,
        Rule::Around => beside(Axis::Y)?,
        Rule::Along | Rule::Across => pole(row.rule, item, state, click, world)?,
        Rule::Ladder => ladder(state, click, pitch, world)?,
        Rule::Above => {
            let at = step(click.pos, Dir::Up, 1);
            let axis = if state.get("axis") == Some("x") { Axis::Z } else { Axis::X };
            if !world.cell(at).replaceable || !cogs::is_valid_cogwheel_position(true, world, at, axis) {
                return None;
            }
            placed.set("axis", axis.name());
            at
        }
    };
    for key in row.copies {
        if let Some(value) = state.get(key) {
            placed.set(key, value);
        }
    }
    Some((pos, placed))
}

/// `useItemOn` of the clicked block for the held `item`.
pub fn on_click(item: &str, click: &Click, pitch: f32, world: &dyn World) -> Answer {
    if click.sneaking {
        return Answer::Pass;
    }
    let Some(state) = world.state(click.pos) else { return Answer::Pass };
    let Some(row) = row(item, &state.name) else { return Answer::Pass };
    // Vanilla's ladder shows the spot but has no `useItemOn` of its own.
    if state.name == WALL_LADDER {
        return Answer::Pass;
    }
    match find(&row, item, &state, click, pitch, world) {
        Some((pos, placed)) => Answer::Place(pos, placed),
        None if row.taken => Answer::Taken,
        None => Answer::Pass,
    }
}

/// The spot shown while `item` is held and the block at `click.pos` looked at (`PlacementHelpers.checkHelpers`), and the
/// state shown there.
pub fn ghost(item: &str, click: &Click, yaw: f32, pitch: f32, world: &dyn World) -> Option<(Pos, State)> {
    if click.sneaking {
        return None;
    }
    let state = world.state(click.pos)?;
    match (item, state.name.as_str()) {
        // `SteamEngineBlock.PlacementHelper`: the shaft two blocks in front.
        ("create:shaft", "create:steam_engine") => {
            let connected = steam_engine::connected_direction(state.get("face")?, state.dir("facing")?);
            let at = step(click.pos, connected, 2);
            let axis = steam_engine::helper_axis(yaw, pitch, connected);
            world.cell(at).replaceable.then(|| (at, State::new("create:shaft").with("axis", axis.name())))
        }
        ("create:metal_girder", "create:metal_girder" | "create:metal_girder_encased_shaft") => {
            let centre: [f64; 3] = std::array::from_fn(|i| click.hit[i] - (f64::from(click.pos[i]) + 0.5));
            let read = |at: Pos| world.state(at).as_ref().and_then(girder_of);
            let (at, axis) = girder::extension(&girder_of(&state)?, click.pos, centre, &read, &|at| world.cell(at).replaceable)?;
            Some((at, State::new(item).with("axis", axis.name())))
        }
        _ => find(&row(item, &state.name)?, item, &state, click, pitch, world),
    }
}

fn girder_of(state: &State) -> Option<girder::State> {
    let encased = match state.name.as_str() {
        "create:metal_girder" => false,
        "create:metal_girder_encased_shaft" => true,
        _ => return None,
    };
    let on = |key: &str| state.flag(key);
    Some(girder::State {
        encased,
        x: on("x"),
        z: on("z"),
        top: on("top"),
        bottom: on("bottom"),
        axis: state.get("axis").and_then(Axis::from_name)?,
    })
}

/// The boxes a preview is drawn with, in blocks, before `cog_placement::GHOST_SCALE`: the block's selection shape.
pub fn ghost_boxes(state: &State) -> Vec<[f64; 6]> {
    let facing = state.dir("facing").unwrap_or(Dir::North);
    let axis = state.get("axis").and_then(Axis::from_name).unwrap_or(Axis::Y);
    match state.name.as_str() {
        "create:mechanical_drill" | "create:mechanical_saw" => vec![layer(facing, 0.0, 12.0)],
        "create:deployer" => vec![layer(facing, 0.0, 12.0), pole_box(facing.axis(), 6.0)],
        "create:copycat_panel" => vec![layer(facing, 0.0, 3.0)],
        "create:copycat_step" => {
            let mut step = layer(facing.opposite(), 0.0, 8.0);
            let top = state.get("half") == Some("top");
            (step[1], step[4]) = if top { (0.5, 1.0) } else { (0.0, 0.5) };
            vec![step]
        }
        "create:display_board" => vec![layer(facing, 3.0, 13.0)],
        "create:gantry_shaft" => vec![pole_box(facing.axis(), 8.0)],
        "create:piston_extension_pole" => vec![pole_box(facing.axis(), 4.0)],
        "create:shaft" => vec![pole_box(axis, 6.0)],
        "create:metal_girder" => vec![pole_box(axis, 8.0)],
        "create:large_cogwheel" => vec![layer(axis_dir(axis), 6.0, 10.0), pole_box(axis, 6.0)],
        name if is_metal_ladder(name) => vec![layer(facing, 0.0, 3.0)],
        name if is_sail(name) => vec![layer(facing, 5.0, 10.0)],
        name if is_cloth(name) => vec![[0.0, 0.0, 0.0, 1.0, 0.0625, 1.0]],
        _ => vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
    }
}

fn axis_dir(axis: Axis) -> Dir {
    Dir::ALL.into_iter().find(|dir| dir.axis() == axis && dir.normal()[axis.index()] > 0).unwrap_or(Dir::Up)
}

/// A slice of the block from `from` to `to` sixteenths off its back, the side away from `facing`.
fn layer(facing: Dir, from: f64, to: f64) -> [f64; 6] {
    let i = facing.axis().index();
    let mut b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let (from, to) = (from / 16.0, to / 16.0);
    (b[i], b[i + 3]) = if facing.normal()[i] > 0 { (from, to) } else { (1.0 - to, 1.0 - from) };
    b
}

/// A pole `width` sixteenths thick through the block along `axis`.
fn pole_box(axis: Axis, width: f64) -> [f64; 6] {
    let (lo, hi) = (0.5 - width / 32.0, 0.5 + width / 32.0);
    let mut b = [lo, lo, lo, hi, hi, hi];
    (b[axis.index()], b[axis.index() + 3]) = (0.0, 1.0);
    b
}

/// `RollerBlockItem.place`: over a full floor the Roller goes one up, so its wheel rolls on it. `spot` is where the click
/// would place it and `face` the side clicked; `None` leaves the placement as it is, `Some(None)` refuses it.
pub fn raised(spot: Pos, face: Dir, floor_is_full: bool, replaceable: &dyn Fn(Pos) -> bool) -> Option<Option<Pos>> {
    if !floor_is_full {
        return None;
    }
    // `BlockPlaceContext.at`: a click on the cell above, which goes on past it when that is taken.
    let above = step(spot, Dir::Up, 1);
    let past = step(above, face, 1);
    Some([above, past].into_iter().find(|at| replaceable(*at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::cog_placement::{Cell, Piece};
    use std::collections::HashMap;

    const HERE: Pos = [0, 0, 0];

    /// Blocks by place; everything else is air.
    #[derive(Default)]
    struct Grid(HashMap<Pos, State>);

    impl Grid {
        fn with(mut self, pos: Pos, state: &str) -> Self {
            self.0.insert(pos, State::parse(state));
            self
        }
    }

    impl cogs::World for Grid {
        fn cell(&self, pos: Pos) -> Cell {
            self.0.get(&pos).map_or(Cell::AIR, |state| Cell {
                piece: Piece::of_block(&state.name),
                axis: state.get("axis").and_then(Axis::from_name),
                replaceable: false,
            })
        }
    }

    impl World for Grid {
        fn state(&self, pos: Pos) -> Option<State> {
            Some(self.0.get(&pos).cloned().unwrap_or_else(|| State::new("minecraft:air")))
        }
        fn sturdy(&self, pos: Pos, _: Dir) -> bool {
            self.0.get(&pos).is_some_and(|state| state.name == "minecraft:stone")
        }
    }

    /// A click near the side of the block at the origin that `towards` points at.
    fn click(towards: Dir) -> Click {
        let n = towards.normal();
        let hit = std::array::from_fn(|i| 0.5 + 0.4 * f64::from(n[i]));
        Click { pos: HERE, face: Dir::Up, hit, sneaking: false, extendo: false }
    }

    fn place(item: &str, grid: &Grid, towards: Dir) -> Answer {
        on_click(item, &click(towards), 0.0, grid)
    }

    #[test]
    fn a_drill_goes_beside_a_drill_and_turns_the_same_way() {
        let grid = Grid::default().with(HERE, "create:mechanical_drill[facing=north,waterlogged=true]");
        let drill = State::parse("create:mechanical_drill[facing=north]");
        assert_eq!(place("create:mechanical_drill", &grid, Dir::East), Answer::Place([1, 0, 0], drill.clone()));
        // Never in front of or behind itself, and past a taken side to the next.
        let grid = grid.with([1, 0, 0], "minecraft:stone");
        let Answer::Place(at, _) = place("create:mechanical_drill", &grid, Dir::East) else { panic!() };
        assert!(at[2] == 0 && at != [1, 0, 0]);
        assert_eq!(place("create:mechanical_saw", &grid, Dir::East), Answer::Pass);
        let sneaking = Click { sneaking: true, ..click(Dir::East) };
        assert_eq!(on_click("create:mechanical_drill", &sneaking, 0.0, &grid), Answer::Pass);
    }

    #[test]
    fn with_no_room_some_clicks_are_used_up_and_some_go_on() {
        let boxed = |block: &str| {
            Dir::ALL.into_iter().fold(Grid::default().with(HERE, block), |grid, dir| grid.with(dir.normal(), "minecraft:stone"))
        };
        assert_eq!(place("create:mechanical_drill", &boxed("create:mechanical_drill[facing=up]"), Dir::East), Answer::Taken);
        assert_eq!(place("create:deployer", &boxed("create:deployer[facing=up]"), Dir::East), Answer::Pass);
    }

    #[test]
    fn rollers_make_a_line_across_their_facing() {
        let roller = "create:mechanical_roller[facing=north]";
        let grid = Grid::default().with(HERE, roller).with([1, 0, 0], roller).with([2, 0, 0], roller);
        assert_eq!(place("create:mechanical_roller", &grid, Dir::East), Answer::Place([3, 0, 0], State::parse(roller)));
        assert_eq!(place("create:mechanical_roller", &grid, Dir::West), Answer::Place([-1, 0, 0], State::parse(roller)));
        // One turned round is on the same axis, one turned aside ends the line.
        let grid = grid.with([3, 0, 0], "create:mechanical_roller[facing=south]").with([4, 0, 0], "create:mechanical_roller[facing=east]");
        assert_eq!(place("create:mechanical_roller", &grid, Dir::East), Answer::Place([-1, 0, 0], State::parse(roller)));
    }

    #[test]
    fn a_gantry_shaft_goes_on_with_its_power_up_to_the_range() {
        let shaft = "create:gantry_shaft[facing=up,powered=true]";
        let mut grid = Grid::default();
        for y in 0..12 {
            grid = grid.with([0, y, 0], shaft);
        }
        let up = click(Dir::Up);
        assert_eq!(on_click("create:gantry_shaft", &up, 0.0, &grid), Answer::Place([0, 12, 0], State::parse(shaft)));
        let grid = grid.with([0, 12, 0], shaft);
        assert_eq!(on_click("create:gantry_shaft", &up, 0.0, &grid), Answer::Place([0, -1, 0], State::parse(shaft)));
        let long = Click { extendo: true, ..up };
        assert_eq!(on_click("create:gantry_shaft", &long, 0.0, &grid), Answer::Place([0, 13, 0], State::parse(shaft)));
    }

    #[test]
    fn ladders_go_on_the_way_the_player_looks() {
        let ladder = "create:brass_ladder[facing=south]";
        let grid = Grid::default().with(HERE, ladder).with([0, 0, -1], "minecraft:stone");
        // Down hangs from the one above; up needs a wall.
        assert_eq!(on_click("create:brass_ladder", &click(Dir::Up), 30.0, &grid), Answer::Place([0, -1, 0], State::parse(ladder)));
        assert_eq!(on_click("create:brass_ladder", &click(Dir::Up), -30.0, &grid), Answer::Pass);
        let grid = grid.with([0, 1, -1], "minecraft:stone");
        assert_eq!(on_click("create:brass_ladder", &click(Dir::Up), -30.0, &grid), Answer::Place([0, 1, 0], State::parse(ladder)));
        // Another metal goes on it too, and vanilla's ladder only shows where.
        let copper = State::parse("create:copper_ladder[facing=south]");
        assert_eq!(on_click("create:copper_ladder", &click(Dir::Up), 30.0, &grid), Answer::Place([0, -1, 0], copper.clone()));
        let grid = grid.with(HERE, "minecraft:ladder[facing=south]");
        assert_eq!(on_click("create:copper_ladder", &click(Dir::Up), -30.0, &grid), Answer::Pass);
        assert_eq!(ghost("create:copper_ladder", &click(Dir::Up), 0.0, -30.0, &grid), Some(([0, 1, 0], copper)));
    }

    #[test]
    fn a_large_cogwheel_goes_on_the_speed_controller() {
        let grid = Grid::default().with(HERE, "create:rotation_speed_controller[axis=x]");
        let cog = State::parse("create:large_cogwheel[axis=z]");
        assert_eq!(place("create:large_cogwheel", &grid, Dir::East), Answer::Place([0, 1, 0], cog));
        assert_eq!(place("create:cogwheel", &grid, Dir::East), Answer::Pass);
        let grid = grid.with([1, 1, 0], "create:large_cogwheel[axis=z]");
        assert_eq!(place("create:large_cogwheel", &grid, Dir::East), Answer::Pass);
    }

    #[test]
    fn sails_and_cloths_take_any_of_their_kind() {
        let grid = Grid::default().with(HERE, "create:red_sail[facing=up]");
        assert_eq!(place("create:white_sail", &grid, Dir::East), Answer::Place([1, 0, 0], State::parse("create:white_sail[facing=up]")));
        assert_eq!(place("create:red_sail", &grid, Dir::Up), Answer::Pass);
        let grid = Grid::default().with(HERE, "create:red_table_cloth");
        assert_eq!(place("create:brass_table_cloth", &grid, Dir::West), Answer::Place([-1, 0, 0], State::new("create:brass_table_cloth")));
    }

    #[test]
    fn the_preview_has_the_blocks_shape() {
        let boxes = |state: &str| ghost_boxes(&State::parse(state));
        assert_eq!(boxes("create:mechanical_drill[facing=north]"), [[0.0, 0.0, 0.25, 1.0, 1.0, 1.0]]);
        assert_eq!(boxes("create:copycat_panel[facing=up]"), [[0.0, 0.0, 0.0, 1.0, 0.1875, 1.0]]);
        assert_eq!(boxes("create:copycat_step[facing=north,half=bottom]"), [[0.0, 0.0, 0.0, 1.0, 0.5, 0.5]]);
        assert_eq!(boxes("create:white_sail[facing=south]"), [[0.0, 0.0, 0.3125, 1.0, 1.0, 0.625]]);
        assert_eq!(boxes("create:gantry_shaft[facing=west]"), [[0.0, 0.25, 0.25, 1.0, 0.75, 0.75]]);
    }

    #[test]
    fn a_roller_over_a_full_floor_goes_one_up() {
        let free = |_: Pos| true;
        assert_eq!(raised(HERE, Dir::Up, false, &free), None);
        assert_eq!(raised(HERE, Dir::Up, true, &free), Some(Some([0, 1, 0])));
        assert_eq!(raised(HERE, Dir::East, true, &|at| at != [0, 1, 0]), Some(Some([1, 1, 0])));
        assert_eq!(raised(HERE, Dir::Up, true, &|_| false), Some(None));
    }
}
