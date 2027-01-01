//! What a Schematic's hologram is made of (`SchematicRenderer`): which blocks are drawn by their model, which sides their
//! neighbours hide and where each model goes, mirrored too. No game types.

use crate::Pos;
use crate::rules::schematic_pose::Pose;
use crate::rules::schematic_transform::Mirror;

/// Create's three renderers: unmirrored, and mirrored each way with the states mirrored as well.
pub const MIRRORS: [Mirror; 3] = [Mirror::None, Mirror::FrontBack, Mirror::LeftRight];

/// How a block is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Not at all: `RenderShape.INVISIBLE`, and what Create leaves out.
    Nothing,
    /// By its model.
    Model,
    /// As a plain box: its model is empty, for its block entity draws it.
    Box,
}

pub fn look(block: &str) -> Look {
    let (mod_id, name) = block.split_once(':').unwrap_or(("minecraft", block));
    let ends = |endings: &[&str]| endings.iter().any(|ending| name.ends_with(ending));
    match mod_id {
        "minecraft" => match name {
            "water" | "lava" | "bubble_column" | "barrier" | "light" | "structure_void" | "moving_piston" => Look::Nothing,
            "piston_head" => Look::Model,
            "conduit" | "decorated_pot" | "end_portal" | "end_gateway" => Look::Box,
            _ if ends(&["_sign", "_banner", "_bed", "shulker_box", "chest", "_head", "_skull", "golem_statue"]) => Look::Box,
            _ => Look::Model,
        },
        "create" => match name {
            "crushing_wheel_controller" => Look::Nothing,
            "belt" | "carriage_anchor" | "chute" | "clipboard" | "contraption_controls" | "controls" | "desk_bell"
            | "display_board" | "factory_gauge" | "fluid_valve" | "hand_crank" | "item_hatch" | "mechanical_drill"
            | "mechanical_harvester" | "mechanical_plough" | "mechanical_roller" | "placard" | "smart_fluid_pipe"
            | "steam_engine" | "stock_link" | "track" | "water_wheel" | "weighted_ejector" => Look::Box,
            _ if ends(&["_funnel", "_door", "nixie_tube", "_postbox", "_toolbox", "_valve_handle", "_backtank", "_bogey"]) => {
                Look::Box
            }
            _ => Look::Model,
        },
        _ => Look::Model,
    }
}

/// The sides of the block at `at` that a whole block covers, by the bits down, up, north, south, west and east; of the
/// mirrored block, whose sides have changed places.
pub fn hidden(at: Pos, solid: impl Fn(Pos) -> bool, mirror: Mirror) -> u8 {
    const TO: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
    sides(|i| solid(std::array::from_fn(|k| at[k] + TO[i][k])), mirror)
}

/// The sides of the block at `at` that an eye at `eye` is behind, by the same bits: they need no drawing.
pub fn behind(at: Pos, eye: [f64; 3], mirror: Mirror) -> u8 {
    const AXIS: [usize; 6] = [1, 1, 2, 2, 0, 0];
    sides(
        |i| {
            let (low, eye) = (f64::from(at[AXIS[i]]), eye[AXIS[i]]);
            if i % 2 == 0 { eye >= low } else { eye <= low + 1.0 }
        },
        mirror,
    )
}

fn sides(is: impl Fn(usize) -> bool, mirror: Mirror) -> u8 {
    let side = match mirror {
        Mirror::None => [0, 1, 2, 3, 4, 5],
        Mirror::FrontBack => [0, 1, 2, 3, 5, 4],
        Mirror::LeftRight => [0, 1, 3, 2, 4, 5],
    };
    (0..6).filter(|&i| is(i)).fold(0, |bits, i| bits | 1 << side[i])
}

/// The renderer of a pose: an index into [`MIRRORS`]. Mirrored both ways is a half turn of the unmirrored one.
pub fn renderer(pose: &Pose) -> usize {
    match pose.scale.map(|scale| scale < 0.0) {
        [true, false] => 1,
        [false, true] => 2,
        _ => 0,
    }
}

/// Where the model of the block at `at` goes: its origin, and what turns it, by rows. The model is the mirrored state's, so the
/// mirror in the pose is taken back within the block.
pub fn copy(pose: &Pose, at: Pos) -> ([f64; 3], [f32; 12]) {
    let flip = match MIRRORS[renderer(pose)] {
        Mirror::None => [1.0, 1.0, 1.0],
        Mirror::FrontBack => [-1.0, 1.0, 1.0],
        Mirror::LeftRight => [1.0, 1.0, -1.0],
    };
    let origin = pose.to_world(std::array::from_fn(|i| f64::from(at[i]) + if flip[i] < 0.0 { 1.0 } else { 0.0 }));
    let linear = pose.linear();
    let turn = std::array::from_fn(|i| match (i / 4, i % 4) {
        (_, 3) => 0.0,
        (row, column) => (linear[row][column] * flip[column]) as f32,
    });
    (origin, turn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_their_entity_draws_are_boxes_and_liquids_are_left_out() {
        for name in ["minecraft:chest", "minecraft:oak_wall_sign", "minecraft:red_bed", "minecraft:shulker_box", "create:belt"] {
            assert_eq!(look(name), Look::Box, "{name}");
        }
        for name in ["minecraft:stone", "minecraft:piston_head", "minecraft:oak_door", "create:shaft", "create:cogwheel", "other:chest"] {
            assert_eq!(look(name), Look::Model, "{name}");
        }
        assert_eq!(look("minecraft:water"), Look::Nothing);
        assert_eq!(look("minecraft:barrier"), Look::Nothing);
    }

    #[test]
    fn a_covered_side_is_hidden_and_changes_place_with_the_mirror() {
        let west = |p: Pos| p == [-1, 0, 0];
        assert_eq!(hidden([0; 3], west, Mirror::None), 1 << 4);
        assert_eq!(hidden([0; 3], west, Mirror::FrontBack), 1 << 5);
        assert_eq!(hidden([0; 3], west, Mirror::LeftRight), 1 << 4);
        assert_eq!(hidden([0; 3], |p| p == [0, 0, -1], Mirror::LeftRight), 1 << 3);
        assert_eq!(hidden([0; 3], |_| true, Mirror::None), 63);
    }

    #[test]
    fn a_side_is_drawn_only_for_an_eye_before_it() {
        // Above, to the north and to the west of the block.
        let eye = [-3.0, 5.0, -2.0];
        assert_eq!(behind([0; 3], eye, Mirror::None), 1 | 1 << 3 | 1 << 5);
        assert_eq!(behind([0; 3], eye, Mirror::FrontBack), 1 | 1 << 3 | 1 << 4);
        assert_eq!(behind([0; 3], eye, Mirror::LeftRight), 1 | 1 << 2 | 1 << 5);
        // Straight above, or in the block: none of its sides, or all but the top.
        assert_eq!(behind([0; 3], [0.5, 3.0, 0.5], Mirror::None), 63 - 2);
        assert_eq!(behind([0; 3], [0.5; 3], Mirror::None), 63);
    }

    /// The model is never turned inside out, and its corners are the corners of the block's place.
    #[test]
    fn a_mirrored_model_keeps_its_outside_out() {
        for scale in [[1.0, 1.0], [-1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]] {
            for turn in [0.0, 90.0, 180.0, 30.0] {
                let pose = Pose { pos: [5.0, 6.0, 7.0], origin: [1.5, 2.0], offset: [0.0, 0.5], turn, scale };
                let (origin, t) = copy(&pose, [1, 0, 2]);
                let t = t.map(f64::from);
                let det = t[0] * (t[5] * t[10] - t[6] * t[9]) - t[1] * (t[4] * t[10] - t[6] * t[8]) + t[2] * (t[4] * t[9] - t[5] * t[8]);
                assert!((det - 1.0).abs() < 1e-6, "{scale:?} {turn}");
                let middle: [f64; 3] = std::array::from_fn(|r| origin[r] + (t[r * 4] + t[r * 4 + 1] + t[r * 4 + 2]) / 2.0);
                let wanted = pose.to_world([1.5, 0.5, 2.5]);
                assert!((0..3).all(|i| (middle[i] - wanted[i]).abs() < 1e-6), "{scale:?} {turn}");
            }
        }
    }
}
