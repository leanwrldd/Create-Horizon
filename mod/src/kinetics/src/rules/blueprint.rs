//! The Crafting Blueprint's rules (`BlueprintEntity`, `BlueprintItem`, `BlueprintRenderer`): how large a plate is and
//! where its cells go, how it is drawn, and crafting a cell's recipe from what a player carries. No game types: the game
//! glue is `machines/blueprint.rs`, the screen `rules/blueprint_screen.rs`.
//!
//! Known differences from Create, for the README:
//! - **Blocks stand in for the entity.** Horizon has no mod entity type, so a plate is made of thin blocks
//!   (`create:crafting_blueprint`), one for each cell, that are put up and break together. A cell needs its block free, so a
//!   plate can't share a block with a torch, and two plates can't share a corner block.

use super::placard::Attach;
use crate::belt::clockwise;
use crate::{Dir, Pos};

/// The ghost slots of one recipe's grid (`BlueprintSection`).
pub const GRID: usize = 9;

/// `BlueprintEntity.interactAt`: the crafts of one click add up to at most this many items.
pub const MAX_CRAFTED: u32 = 64;

// ---- the plate ----------------------------------------------------------------------------------------------------

/// `BlueprintEntity`'s constructor: the largest size that fits is taken.
pub const LARGEST: i32 = 3;

/// Which way the plate's columns and rows go (`survives`' `newDirection` and `upDirection`). The block's `facing` on a
/// floor is the one towards the player, on a ceiling the way they look; `verticalOrientation` is the way they look.
pub fn axes(face: Attach, facing: Dir) -> (Dir, Dir) {
    match face {
        Attach::Wall => (clockwise(facing).opposite(), Dir::Up),
        Attach::Floor => (clockwise(facing).opposite(), facing.opposite()),
        Attach::Ceiling => (clockwise(facing), facing.opposite()),
    }
}

/// The cells of a plate of `size` put at `pos`, by column and then row: `(column, row, block)`. The one at `pos` is in the
/// middle of a 3x3 and at the lower left of a 2x2.
pub fn cells(pos: Pos, face: Attach, facing: Dir, size: i32) -> Vec<(i32, i32, Pos)> {
    let (right, up) = axes(face, facing);
    let (right, up) = (right.normal(), up.normal());
    let from = -((size - 1) / 2);
    let at = |col: i32, row: i32| {
        std::array::from_fn(|i| pos[i] + right[i] * (col + from) + up[i] * (row + from))
    };
    (0..size).flat_map(|row| (0..size).map(move |col| (col, row))).map(|(col, row)| (col, row, at(col, row))).collect()
}

/// The cell a plate of `size` was put at: it draws the plate.
pub fn anchor(size: i32) -> (i32, i32) {
    let at = (size - 1) / 2;
    (at, at)
}

/// Where the plate was put, from one of its cells.
pub fn anchor_of(cell: Pos, col: i32, row: i32, face: Attach, facing: Dir, size: i32) -> Pos {
    let (right, up) = axes(face, facing);
    let (right, up) = (right.normal(), up.normal());
    let (c, r) = anchor(size);
    std::array::from_fn(|i| cell[i] + right[i] * (c - col) + up[i] * (r - row))
}

/// The size a plate gets at `pos`: the largest whose every cell `fits`.
pub fn size_at(pos: Pos, face: Attach, facing: Dir, mut fits: impl FnMut(Pos) -> bool) -> i32 {
    (2..=LARGEST)
        .rev()
        .find(|size| cells(pos, face, facing, *size).into_iter().all(|(_, _, at)| at == pos || fits(at)))
        .unwrap_or(1)
}

/// `BlueprintRenderer`: the turns about y and then x, in degrees, that stand a south-facing picture on the plate.
pub fn turns(face: Attach, facing: Dir) -> (f32, f32) {
    let yaw = match facing {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        _ => 270.0,
    };
    match face {
        Attach::Wall => (-yaw, 0.0),
        Attach::Floor => (-yaw, -90.0),
        Attach::Ceiling => (-(180.0 + yaw), 90.0),
    }
}

/// How far the plate's middle is from its block's, towards what it hangs on (`calculateBoundingBox`).
pub const BACK: f32 = 0.46875;
/// Half as thick as the plate, and a hair: where its items lie.
pub const ITEM_LIFT: f32 = 1.0 / 32.0 + 0.001;
pub const ITEM_SCALE: [f32; 3] = [0.5, 0.5, 1.0 / 1024.0];
/// The second item, in the first one's own scale.
pub const SECOND_OFFSET: [f32; 3] = [0.325, -0.325, 1.0];
pub const SECOND_SCALE: f32 = 0.625;

/// `AllPartialModels.CRAFTING_BLUEPRINT_1x1` and its larger ones.
pub fn model(size: i32) -> &'static str {
    match size {
        3 => MODELS[2],
        2 => MODELS[1],
        _ => MODELS[0],
    }
}
pub const MODELS: [&str; 3] = [
    "create:entity/crafting_blueprint_small",
    "create:entity/crafting_blueprint_medium",
    "create:entity/crafting_blueprint_large",
];

// ---- crafting -----------------------------------------------------------------------------------------------------

/// One carried slot a recipe's ingredients are looked for in: the stack and how many it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried<S> {
    pub stack: S,
    pub count: u32,
}

/// What a click's crafting did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session<S> {
    /// The ingredients of each craft, in grid order.
    pub grids: Vec<[Option<S>; GRID]>,
    /// What was taken: the carried slot (as listed) and how many.
    pub taken: Vec<(usize, u32)>,
    /// How many items the crafts made.
    pub crafted: u32,
    /// The first ghost slot nothing carried fills, when the last attempt stopped for that.
    pub missing: Option<usize>,
}

/// `BlueprintEntity.interactAt`'s crafting: for each ghost slot in turn the first carried slot that
/// passes `fits` gives one item; `make` says how many items the grid makes (none if it matches no
/// recipe). With `repeat` (sneaking) it goes on until something fails or 64 items are made. Slots
/// are listed in the order the inventory is searched.
pub fn craft<S: Clone, R>(
    requests: &[Option<R>; GRID],
    carried: &[Carried<S>],
    repeat: bool,
    fits: &mut dyn FnMut(&R, &S) -> bool,
    make: &mut dyn FnMut(&[Option<S>; GRID]) -> Option<u32>,
) -> Session<S> {
    let mut left: Vec<u32> = carried.iter().map(|c| c.count).collect();
    let mut session = Session { grids: Vec::new(), taken: Vec::new(), crafted: 0, missing: None };
    loop {
        let mut grid: [Option<S>; GRID] = Default::default();
        let mut took: Vec<(usize, u32)> = Vec::new();
        let mut ok = true;
        for (slot, request) in requests.iter().enumerate() {
            let Some(request) = request else {
                continue;
            };
            let found = carried
                .iter()
                .enumerate()
                .find(|(index, c)| left[*index] > 0 && fits(request, &c.stack));
            let Some((index, c)) = found else {
                session.missing = Some(slot);
                ok = false;
                break;
            };
            left[index] -= 1;
            took.push((index, 1));
            grid[slot] = Some(c.stack.clone());
        }
        if ok {
            match make(&grid) {
                Some(made) if session.crafted + made <= MAX_CRAFTED => {
                    session.crafted += made;
                    session.grids.push(grid);
                    for (index, n) in took.iter().copied() {
                        match session.taken.iter_mut().find(|(i, _)| *i == index) {
                            Some((_, have)) => *have += n,
                            None => session.taken.push((index, n)),
                        }
                    }
                    session.missing = None;
                    if repeat {
                        continue;
                    }
                }
                _ => ok = false,
            }
        }
        if !ok {
            // What this attempt took goes back: the counts are only worked out, nothing was removed.
            for (index, n) in took {
                left[index] += n;
            }
        }
        return session;
    }
}

/// What a click on a cell would do, for the strip over the hotbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview<S, R> {
    /// The carried items it takes, and the ghost items nothing carried stands for.
    pub have: Vec<(S, u32)>,
    pub missing: Vec<(R, u32)>,
    pub crafted: u32,
    /// Everything is there, and makes nothing.
    pub invalid: bool,
}

/// `BlueprintOverlayRenderer.rebuild`: [`craft`]'s crafts, or, when not even one can be made, what is there for it and what
/// isn't. `stacks_to` is how many of an item go in one slot; nine slots of each show.
pub fn preview<S: Clone + PartialEq, R: Clone + PartialEq>(
    requests: &[Option<R>; GRID],
    carried: &[Carried<S>],
    repeat: bool,
    fits: &mut dyn FnMut(&R, &S) -> bool,
    make: &mut dyn FnMut(&[Option<S>; GRID]) -> Option<u32>,
    stacks_to: &dyn Fn(&S) -> u32,
) -> Preview<S, R> {
    fn add<T: PartialEq>(list: &mut Vec<(T, u32)>, item: T, most: u32) {
        match list.iter_mut().find(|(have, count)| *have == item && *count < most) {
            Some((_, count)) => *count += 1,
            None => list.push((item, 1)),
        }
    }
    let session = craft(requests, carried, repeat, fits, make);
    let mut out = Preview { have: Vec::new(), missing: Vec::new(), crafted: session.crafted, invalid: false };
    let mut take = |stack: S| {
        let most = stacks_to(&stack);
        add(&mut out.have, stack, most);
    };
    if session.grids.is_empty() {
        let mut left: Vec<u32> = carried.iter().map(|c| c.count).collect();
        for request in requests.iter().flatten() {
            let found = carried.iter().enumerate().find(|(index, c)| left[*index] > 0 && fits(request, &c.stack));
            match found {
                Some((index, c)) => {
                    left[index] -= 1;
                    take(c.stack.clone());
                }
                None => add(&mut out.missing, request.clone(), MAX_CRAFTED),
            }
        }
        out.invalid = out.missing.is_empty();
    } else {
        session.grids.into_iter().flatten().flatten().for_each(take);
    }
    out.have.truncate(GRID);
    out.missing.truncate(GRID);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_grows_right_and_up_from_where_it_is_put() {
        // On a wall's south side, seen from the south: right is east.
        assert_eq!(axes(Attach::Wall, Dir::South), (Dir::East, Dir::Up));
        let two = cells([0, 0, 0], Attach::Wall, Dir::South, 2);
        assert_eq!(two, vec![(0, 0, [0, 0, 0]), (1, 0, [1, 0, 0]), (0, 1, [0, 1, 0]), (1, 1, [1, 1, 0])]);
        let three = cells([5, 5, 5], Attach::Wall, Dir::South, 3);
        assert_eq!(three[0], (0, 0, [4, 4, 5]));
        assert_eq!(three[4], (1, 1, [5, 5, 5]));
        assert_eq!(three[8], (2, 2, [6, 6, 5]));
        // On a floor its top is away from the player, who looks north here.
        assert_eq!(axes(Attach::Floor, Dir::South), (Dir::East, Dir::North));
        // On a ceiling, `verticalOrientation.getOpposite()` is up.
        assert_eq!(axes(Attach::Ceiling, Dir::North), (Dir::East, Dir::South));
    }

    #[test]
    fn every_cell_finds_the_block_the_plate_was_put_at() {
        for face in [Attach::Wall, Attach::Floor, Attach::Ceiling] {
            for facing in [Dir::North, Dir::South, Dir::West, Dir::East] {
                for size in 1..=LARGEST {
                    for (col, row, at) in cells([3, 4, 5], face, facing, size) {
                        assert_eq!(anchor_of(at, col, row, face, facing, size), [3, 4, 5]);
                        assert_eq!((col, row) == anchor(size), at == [3, 4, 5]);
                    }
                }
            }
        }
    }

    #[test]
    fn the_largest_plate_that_fits_is_put_up() {
        let at = |fits: &dyn Fn(Pos) -> bool| size_at([0, 0, 0], Attach::Wall, Dir::South, |p| fits(p));
        assert_eq!(at(&|_| true), 3);
        // Something to the left or below: only up and right are left.
        assert_eq!(at(&|p| p[0] >= 0 && p[1] >= 0), 2);
        assert_eq!(at(&|p| p[1] <= 0), 1);
    }

    #[test]
    fn the_picture_stands_the_way_the_cells_go() {
        // The turned x axis is the columns', the turned y axis the rows'.
        let turn = |face, facing, v: [f32; 3]| {
            let (y, x) = turns(face, facing);
            let (sin, cos) = x.to_radians().sin_cos();
            let v = [v[0], v[1] * cos - v[2] * sin, v[1] * sin + v[2] * cos];
            let (sin, cos) = y.to_radians().sin_cos();
            [v[0] * cos + v[2] * sin, v[1], v[2] * cos - v[0] * sin].map(|v| v.round() as i32)
        };
        for face in [Attach::Wall, Attach::Floor, Attach::Ceiling] {
            for facing in [Dir::North, Dir::South, Dir::West, Dir::East] {
                let (right, up) = axes(face, facing);
                assert_eq!(turn(face, facing, [1.0, 0.0, 0.0]), right.normal(), "{face:?} {facing:?}");
                assert_eq!(turn(face, facing, [0.0, 1.0, 0.0]), up.normal(), "{face:?} {facing:?}");
                let out = super::super::placard::connected_direction(face, facing);
                assert_eq!(turn(face, facing, [0.0, 0.0, 1.0]), out.normal(), "{face:?} {facing:?}");
            }
        }
    }

    fn requests(items: [Option<&'static str>; GRID]) -> [Option<&'static str>; GRID] {
        items
    }

    fn carried(list: &[(&'static str, u32)]) -> Vec<Carried<&'static str>> {
        list.iter().map(|(stack, count)| Carried { stack: *stack, count: *count }).collect()
    }

    #[test]
    fn one_craft_takes_one_of_each_ingredient() {
        let wanted = requests([Some("plank"), None, None, Some("plank"), None, None, None, None, None]);
        let inventory = carried(&[("dirt", 5), ("plank", 3)]);
        let session = craft(&wanted, &inventory, false, &mut |want, have| want == have, &mut |grid| {
            (grid.iter().flatten().count() == 2).then_some(4)
        });
        assert_eq!(session.crafted, 4);
        assert_eq!(session.taken, vec![(1, 2)]);
        assert_eq!(session.grids.len(), 1);
        assert_eq!(session.missing, None);
    }

    #[test]
    fn sneaking_crafts_until_the_ingredients_run_out() {
        let wanted = requests([Some("plank"), Some("plank"), None, None, None, None, None, None, None]);
        let inventory = carried(&[("plank", 5)]);
        let session = craft(&wanted, &inventory, true, &mut |a, b| a == b, &mut |_| Some(1));
        // Two planks a craft: two crafts, the fifth plank is left over.
        assert_eq!(session.crafted, 2);
        assert_eq!(session.taken, vec![(0, 4)]);
        assert_eq!(session.missing, Some(1));
    }

    #[test]
    fn a_missing_ingredient_takes_nothing_and_says_which() {
        let wanted = requests([Some("plank"), Some("stick"), None, None, None, None, None, None, None]);
        let inventory = carried(&[("plank", 9)]);
        let session = craft(&wanted, &inventory, false, &mut |a, b| a == b, &mut |_| Some(1));
        assert_eq!(session.crafted, 0);
        assert!(session.taken.is_empty());
        assert_eq!(session.missing, Some(1));
    }

    #[test]
    fn a_grid_that_makes_nothing_takes_nothing() {
        let wanted = requests([Some("plank"), None, None, None, None, None, None, None, None]);
        let inventory = carried(&[("plank", 9)]);
        let session = craft(&wanted, &inventory, false, &mut |a, b| a == b, &mut |_| None);
        assert_eq!(session.crafted, 0);
        assert!(session.taken.is_empty());
    }

    #[test]
    fn the_strip_shows_what_a_click_takes_or_lacks() {
        let wanted = requests([Some("plank"), Some("plank"), Some("stick"), None, None, None, None, None, None]);
        let show = |inventory: &[(&'static str, u32)], repeat, made: Option<u32>| {
            preview(&wanted, &carried(inventory), repeat, &mut |a, b| a == b, &mut |_| made, &|_| 3)
        };
        // One plank of two is there, and no stick.
        let short = show(&[("plank", 1)], false, Some(1));
        assert_eq!((short.have, short.missing), (vec![("plank", 1)], vec![("plank", 1), ("stick", 1)]));
        assert!(!short.invalid && short.crafted == 0);
        // Sneaking: twice, in slots of three.
        let twice = show(&[("plank", 2), ("stick", 2), ("plank", 9)], true, Some(1));
        assert_eq!(twice.crafted, 2);
        assert_eq!(twice.have, vec![("plank", 3), ("stick", 2), ("plank", 1)]);
        // All there, and no such recipe.
        let wrong = show(&[("plank", 2), ("stick", 1)], false, None);
        assert!(wrong.invalid && wrong.crafted == 0 && wrong.missing.is_empty());
    }

    #[test]
    fn sixty_four_items_at_most_come_out_of_one_click() {
        let wanted = requests([Some("log"), None, None, None, None, None, None, None, None]);
        let inventory = carried(&[("log", 100)]);
        let session = craft(&wanted, &inventory, true, &mut |a, b| a == b, &mut |_| Some(4));
        assert_eq!(session.crafted, 64);
        assert_eq!(session.grids.len(), 16);
        assert_eq!(session.taken, vec![(0, 16)]);
    }
}
