//! The Cart Assembler's rules: what it does to a minecart that passes (`CartAssemblerBlock`:
//! `CartAssemblerAction`, `getActionForCart`, `canAssembleTo`, `CartAssembleRailType`), the
//! movement modes (`CartMovementMode`), the way a structure turns on a cart
//! (`OrientedContraptionEntity`) and how a cart is picked up and put back
//! (`MinecartContraptionItem`). Plain values; the game glue is `machines/cart_assembler.rs` and
//! `machines/minecart_contraption.rs`.
//!
//! Known differences from Create:
//! - A structure is not an entity: it is kept in an attachment on a chicken that rides the cart (an
//!   entity a mod can ride and draw on), drawn by `render_living_pre`, and has no collision.
//! - The structure's heading is worked out by the client from the cart's movement (`updateOrientation`'s
//!   approach to the target yaw); the server never needs it, because a structure is set down at the
//!   assembler's own direction (`disassemble` forces `yaw`), so a reload restarts the turn from the
//!   initial orientation.
//! - Actors (drills, harvesters...) don't run on a cart, so `ROTATE_PAUSED` behaves as `ROTATE`.
//! - Two carts coupled through a contraption (`connectedCart`, `OnCoupling`) are not assembled.

use crate::{Axis, Dir};

/// `CartAssembleRailType`: the rail a Cart Assembler is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailType {
    Regular,
    PoweredRail,
    DetectorRail,
    ActivatorRail,
    ControllerRail,
}

impl RailType {
    /// The rail block the assembler stands for (`CartAssembleRailType.getBlock`).
    pub const fn block(self) -> &'static str {
        match self {
            RailType::Regular => "minecraft:rail",
            RailType::PoweredRail => "minecraft:powered_rail",
            RailType::DetectorRail => "minecraft:detector_rail",
            RailType::ActivatorRail => "minecraft:activator_rail",
            RailType::ControllerRail => "create:controller_rail",
        }
    }
}

/// `CartAssemblerBlock.CartAssemblerAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Assemble,
    Disassemble,
    AssembleAccelerate,
    DisassembleBrake,
    AssembleAccelerateDirectional,
    Pass,
}

impl Action {
    pub const fn should_assemble(self) -> bool {
        matches!(self, Action::Assemble | Action::AssembleAccelerate | Action::AssembleAccelerateDirectional)
    }

    pub const fn should_disassemble(self) -> bool {
        matches!(self, Action::Disassemble | Action::DisassembleBrake)
    }
}

/// `CartAssemblerBlock.getActionForCart`: what an assembler of `rail` does to a passing cart,
/// `powered` being its redstone state and `has_passengers` whether the cart carries anyone.
pub fn action_for_cart(rail: RailType, powered: bool, has_passengers: bool) -> Action {
    match rail {
        RailType::ActivatorRail => if powered { Action::Disassemble } else { Action::Pass },
        RailType::ControllerRail => {
            if powered { Action::AssembleAccelerateDirectional } else { Action::DisassembleBrake }
        }
        RailType::DetectorRail => if has_passengers { Action::Disassemble } else { Action::AssembleAccelerate },
        RailType::PoweredRail => if powered { Action::AssembleAccelerate } else { Action::DisassembleBrake },
        RailType::Regular => if powered { Action::Assemble } else { Action::Disassemble },
    }
}

/// `CartAssemblerBlock.canAssembleTo`: a cart that can be ridden, or a furnace or chest cart.
pub fn can_assemble_to(cart_kind: &str, can_be_ridden: bool) -> bool {
    can_be_ridden || matches!(cart_kind, "minecraft:furnace_minecart" | "minecraft:chest_minecart")
}

/// `CartAssemblerBlockEntity.assemblyCooldown`: ticks between two looks at a passing cart.
pub const ASSEMBLY_COOLDOWN: i32 = 8;

/// `CartMovementMode`, the assembler's scroll option.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Turns to face where the cart goes.
    #[default]
    Rotate,
    /// As `Rotate`, but the actors pause while it turns.
    RotatePaused,
    /// Keeps the facing it was assembled with.
    RotationLocked,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Rotate, Mode::RotatePaused, Mode::RotationLocked];

    pub const fn name(self) -> &'static str {
        match self {
            Mode::Rotate => "rotate",
            Mode::RotatePaused => "rotate_paused",
            Mode::RotationLocked => "rotation_locked",
        }
    }

    pub fn from_index(index: i32) -> Mode {
        Mode::ALL.get(usize::try_from(index).unwrap_or(0)).copied().unwrap_or_default()
    }

    pub const fn index(self) -> i32 {
        match self {
            Mode::Rotate => 0,
            Mode::RotatePaused => 1,
            Mode::RotationLocked => 2,
        }
    }

    /// `ScrollOptionBehaviour` steps through the options and wraps.
    pub fn next(self) -> Mode {
        Mode::from_index((self.index() + 1) % 3)
    }
}

impl RailType {
    pub const ALL: [RailType; 5] = [
        RailType::Regular,
        RailType::PoweredRail,
        RailType::DetectorRail,
        RailType::ActivatorRail,
        RailType::ControllerRail,
    ];

    /// `getSerializedName`: the `rail_type` property's value.
    pub const fn name(self) -> &'static str {
        match self {
            RailType::Regular => "regular",
            RailType::PoweredRail => "powered_rail",
            RailType::DetectorRail => "detector_rail",
            RailType::ActivatorRail => "activator_rail",
            RailType::ControllerRail => "controller_rail",
        }
    }

    pub fn from_name(name: &str) -> Option<RailType> {
        RailType::ALL.into_iter().find(|t| t.name() == name)
    }

    /// `CartAssembleRailType.matches`: the rail type a rail block is, if it is one of these.
    pub fn of_block(block: &str) -> Option<RailType> {
        RailType::ALL.into_iter().find(|t| t.block() == block)
    }
}

/// `CartAssemblerBlock.getRailBlock`: the rail the assembler stands for, `shape` being its own
/// `shape` property, and `backwards` copied onto a Controller Rail.
pub fn rail_state(rail: RailType, shape: &str, backwards: bool) -> (String, Vec<(String, String)>) {
    let mut props = vec![("shape".to_owned(), shape.to_owned())];
    if rail == RailType::ControllerRail {
        props.push(("backwards".to_owned(), backwards.to_string()));
    }
    (rail.block().to_owned(), props)
}

/// The `shape` values an assembler may have (`RAIL_SHAPE`): straight and level.
pub fn is_assembler_shape(shape: &str) -> bool {
    matches!(shape, "east_west" | "north_south")
}

/// `getHorizontalDirection`: where the assembler points, `backwards` turning it round. An east-west
/// assembler points west, a north-south one north.
pub fn horizontal_direction(shape: &str, backwards: bool) -> Dir {
    let pointing = if shape == "east_west" { Dir::West } else { Dir::North };
    if backwards { pointing.opposite() } else { pointing }
}

/// `CartAssemblerBlockItem.tryPlaceAssembler`: the `backwards` a new assembler gets when its rail has
/// none: the player's horizontal direction is a positive one.
pub fn backwards_for_player(facing: Dir) -> bool {
    facing.sign() > 0
}

/// `createAnchor`: the axis of the Minecart Anchor block that stands for the assembler in a structure.
pub fn anchor_axis(shape: &str) -> Axis {
    if shape == "north_south" { Axis::Z } else { Axis::X }
}

/// `Direction.toYRot`: south 0, west 90, north 180, east 270. Vertical directions have none.
pub fn yaw_of(dir: Dir) -> f32 {
    match dir {
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        Dir::South | Dir::Up | Dir::Down => 0.0,
    }
}

/// `Direction.fromYRot`.
pub fn dir_of_yaw(yaw: f32) -> Dir {
    match (yaw / 90.0 + 0.5).floor().rem_euclid(4.0) as i32 {
        0 => Dir::South,
        1 => Dir::West,
        2 => Dir::North,
        _ => Dir::East,
    }
}

/// `AbstractContraptionEntity.yawFromVector`: the heading of a horizontal motion, in `toYRot` degrees.
pub fn yaw_from_vector(x: f64, z: f64) -> f32 {
    (((3.0 * std::f64::consts::PI / 2.0 + z.atan2(x)) / std::f64::consts::PI * 180.0) as f32).rem_euclid(360.0)
}

/// `AngleHelper.getShortestAngleDiff`: from `current` to `target`, within -180 to 180.
pub fn shortest_angle_diff(current: f32, target: f32) -> f32 {
    let diff = (target - current).rem_euclid(360.0);
    if diff > 180.0 { diff - 360.0 } else { diff }
}

/// `OrientedContraptionEntity.updateOrientation` for a cart, one tick: where `yaw` goes given the
/// cart's horizontal `motion` (x, z). `locked` is `ROTATION_LOCKED`; a cart that doesn't move keeps its
/// `target`. `moved` is how far the cart went since the last tick (it picks the way round a half turn).
/// `width` is the structure's extent along x, which slows the turn of a wide one. Returns `(yaw, target)`.
pub fn orient(yaw: f32, target: f32, motion: [f64; 2], moved: [f64; 2], width: f32, locked: bool) -> (f32, f32) {
    if locked {
        return (yaw, target);
    }
    let length = (motion[0] * motion[0] + motion[1] * motion[1]).sqrt();
    let mut target = target;
    if length > 0.0 {
        target = yaw_from_vector(motion[0] / length, motion[1] / length).rem_euclid(360.0);
    }
    let max_approach = (length * 12.0 / f64::from((width / 6.0).max(1.0))) as f32;
    let hint = if moved[0] != 0.0 || moved[1] != 0.0 {
        shortest_angle_diff(yaw, yaw_from_vector(moved[0], moved[1]))
    } else {
        0.0
    };
    let mut approach = shortest_angle_diff(yaw, target);
    // `getShortestAngleDiff(a, b, hint)`: a half turn goes the way the cart moves.
    if (approach.abs() - 180.0).abs() < 0.001 {
        approach = if hint < 0.0 { -180.0 } else { 180.0 };
    }
    approach = approach.clamp(-max_approach, max_approach);
    let mut next = yaw + approach;
    if shortest_angle_diff(next, target).abs() < 1.0 {
        next = target;
    }
    (next, target)
}

/// The turn a structure gets when it is set down: `OrientedContraptionEntity.makeStructureTransform`
/// is `-yaw + initialYaw` about Y, and `disassemble` first sets `yaw` to the assembler's direction.
pub fn set_down_angle(initial_yaw: f32, assembler_direction: Dir) -> f32 {
    initial_yaw - yaw_of(assembler_direction)
}

/// `ASSEMBLE_ACCELERATE` with a cart in motion: it leaves along its way, but away from a solid block on
/// either end of the rail (`CartAssemblerBlockEntity.tryAssemble`). `direction` is the cart's motion
/// direction, `blocked` says whether the cell beside the assembler in that direction is solid.
pub fn accelerate_direction(direction: Dir, axis: Axis, blocked: &dyn Fn(Dir) -> bool) -> Dir {
    let mut facing = direction;
    let ends = if axis == Axis::X { [Dir::West, Dir::East] } else { [Dir::North, Dir::South] };
    for d in ends {
        if blocked(d) {
            facing = d.opposite();
        }
    }
    facing
}

/// The motion the assembler gives a cart: `facing` at the rail's top speed (`getRailMaxSpeed`).
pub fn accelerate_to(facing: Dir, speed: f64) -> [f64; 3] {
    let n = facing.normal();
    [f64::from(n[0]) * speed, f64::from(n[1]) * speed, f64::from(n[2]) * speed]
}

/// `DISASSEMBLE_BRAKE`: the cart eases to the middle of the assembler.
pub fn brake(centre_minus_cart: [f64; 3]) -> [f64; 3] {
    [centre_minus_cart[0] / 16.0, 0.0, centre_minus_cart[2] / 16.0]
}

/// `tryAssemble`'s test for accelerating: only a cart that moves (`length > 1/128`).
pub fn is_moving(motion: [f64; 3]) -> bool {
    (motion[0] * motion[0] + motion[1] * motion[1] + motion[2] * motion[2]).sqrt() > 1.0 / 128.0
}

/// `MinecartContraptionItem.create`: the item a cart of this kind becomes when picked up.
pub fn item_for_cart(cart_kind: &str) -> Option<&'static str> {
    match cart_kind {
        "minecraft:minecart" => Some("create:minecart_contraption"),
        "minecraft:furnace_minecart" => Some("create:furnace_minecart_contraption"),
        "minecraft:chest_minecart" => Some("create:chest_minecart_contraption"),
        _ => None,
    }
}

/// `MinecartContraptionItem`'s type: the cart an item places.
pub fn cart_for_item(item: &str) -> Option<&'static str> {
    match item {
        "create:minecart_contraption" => Some("minecraft:minecart"),
        "create:furnace_minecart_contraption" => Some("minecraft:furnace_minecart"),
        "create:chest_minecart_contraption" => Some("minecraft:chest_minecart"),
        _ => None,
    }
}

/// `MinecartContraptionItem.useOn`: a new cart stands on its rail, 0.0625 up, and half a block higher on a slope.
pub fn cart_height(ascending: bool) -> f64 {
    if ascending { 0.5625 } else { 0.0625 }
}

/// The saved size above which a structure can't be picked up (`ContraptionPickupLimiting`), in bytes.
pub const PICKUP_LIMIT: usize = 2_000_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_regular_assembler_follows_its_power() {
        assert_eq!(action_for_cart(RailType::Regular, true, false), Action::Assemble);
        assert_eq!(action_for_cart(RailType::Regular, false, false), Action::Disassemble);
    }

    #[test]
    fn a_powered_rail_assembler_also_holds_and_releases_the_cart() {
        assert_eq!(action_for_cart(RailType::PoweredRail, true, false), Action::AssembleAccelerate);
        assert_eq!(action_for_cart(RailType::PoweredRail, false, false), Action::DisassembleBrake);
        assert_eq!(action_for_cart(RailType::ControllerRail, true, false), Action::AssembleAccelerateDirectional);
        assert_eq!(action_for_cart(RailType::ControllerRail, false, false), Action::DisassembleBrake);
    }

    #[test]
    fn detector_and_activator_assemblers_read_the_cart_and_the_signal() {
        assert_eq!(action_for_cart(RailType::DetectorRail, false, false), Action::AssembleAccelerate);
        assert_eq!(action_for_cart(RailType::DetectorRail, false, true), Action::Disassemble);
        assert_eq!(action_for_cart(RailType::ActivatorRail, true, false), Action::Disassemble);
        assert_eq!(action_for_cart(RailType::ActivatorRail, false, false), Action::Pass);
    }

    #[test]
    fn only_some_carts_take_a_structure() {
        assert!(can_assemble_to("minecraft:minecart", true));
        assert!(can_assemble_to("minecraft:furnace_minecart", false));
        assert!(can_assemble_to("minecraft:chest_minecart", false));
        assert!(!can_assemble_to("minecraft:hopper_minecart", false));
        assert!(Action::AssembleAccelerate.should_assemble() && Action::DisassembleBrake.should_disassemble());
        assert!(!Action::Pass.should_assemble() && !Action::Pass.should_disassemble());
        assert_eq!(RailType::ControllerRail.block(), "create:controller_rail");
    }

    #[test]
    fn the_assembler_points_along_its_rail_and_backwards_turns_it() {
        assert_eq!(horizontal_direction("east_west", false), Dir::West);
        assert_eq!(horizontal_direction("east_west", true), Dir::East);
        assert_eq!(horizontal_direction("north_south", false), Dir::North);
        assert_eq!(horizontal_direction("north_south", true), Dir::South);
        assert_eq!(anchor_axis("north_south"), Axis::Z);
        assert_eq!(anchor_axis("east_west"), Axis::X);
        assert!(backwards_for_player(Dir::East) && backwards_for_player(Dir::South));
        assert!(!backwards_for_player(Dir::West));
    }

    #[test]
    fn only_straight_level_rails_become_assemblers() {
        assert!(is_assembler_shape("east_west") && is_assembler_shape("north_south"));
        assert!(!is_assembler_shape("ascending_east") && !is_assembler_shape("south_east"));
        assert_eq!(RailType::of_block("minecraft:powered_rail"), Some(RailType::PoweredRail));
        assert_eq!(RailType::of_block("create:controller_rail"), Some(RailType::ControllerRail));
        assert_eq!(RailType::of_block("minecraft:oak_planks"), None);
        assert_eq!(RailType::from_name("powered_rail"), Some(RailType::PoweredRail));
        let (block, props) = rail_state(RailType::ControllerRail, "east_west", true);
        assert_eq!(block, "create:controller_rail");
        assert!(props.contains(&("backwards".to_owned(), "true".to_owned())));
        assert_eq!(rail_state(RailType::Regular, "north_south", true).1.len(), 1);
    }

    #[test]
    fn the_modes_cycle() {
        assert_eq!(Mode::default(), Mode::Rotate);
        assert_eq!(Mode::Rotate.next(), Mode::RotatePaused);
        assert_eq!(Mode::RotationLocked.next(), Mode::Rotate);
        assert_eq!(Mode::from_index(2), Mode::RotationLocked);
        assert_eq!(Mode::from_index(9), Mode::Rotate);
    }

    #[test]
    fn yaws_follow_minecrafts_directions() {
        assert_eq!(yaw_of(Dir::South), 0.0);
        assert_eq!(yaw_of(Dir::West), 90.0);
        assert_eq!(yaw_of(Dir::East), 270.0);
        for d in [Dir::North, Dir::South, Dir::East, Dir::West] {
            assert_eq!(dir_of_yaw(yaw_of(d)), d);
        }
        // Moving south (+z) faces yaw 0 (or 360), west (-x) yaw 90, north 180, east 270.
        assert!(yaw_from_vector(0.0, 1.0) < 1e-3 || (yaw_from_vector(0.0, 1.0) - 360.0).abs() < 1e-3);
        assert!((yaw_from_vector(-1.0, 0.0) - 90.0).abs() < 1e-3);
        assert!((yaw_from_vector(0.0, -1.0) - 180.0).abs() < 1e-3);
        assert!((yaw_from_vector(1.0, 0.0) - 270.0).abs() < 1e-3);
    }

    #[test]
    fn a_structure_is_set_down_at_the_assemblers_direction() {
        // Assembled facing west, set down at a north-pointing assembler: a quarter turn.
        assert_eq!(set_down_angle(yaw_of(Dir::West), Dir::North), -90.0);
        assert_eq!(set_down_angle(yaw_of(Dir::West), Dir::West), 0.0);
    }

    #[test]
    fn a_cart_turns_its_structure_towards_where_it_goes() {
        // Facing south, the cart heads west (90 degrees): it approaches at 12 degrees per block of speed a tick.
        let (yaw, target) = orient(0.0, 0.0, [-0.4, 0.0], [-0.4, 0.0], 1.0, false);
        assert!((target - 90.0).abs() < 1e-3);
        assert!((yaw - 4.8).abs() < 1e-3);
        // It arrives and stays.
        let mut yaw = 85.0;
        for _ in 0..3 {
            yaw = orient(yaw, 90.0, [-0.4, 0.0], [-0.4, 0.0], 1.0, false).0;
        }
        assert_eq!(yaw, 90.0);
        // A stopped cart keeps its target and doesn't move on.
        let (stay, kept) = orient(30.0, 90.0, [0.0, 0.0], [0.0, 0.0], 1.0, false);
        assert_eq!((stay, kept), (30.0, 90.0));
        // A locked structure never turns.
        assert_eq!(orient(0.0, 0.0, [-0.4, 0.0], [-0.4, 0.0], 1.0, true), (0.0, 0.0));
    }

    #[test]
    fn a_wide_structure_turns_slower() {
        let narrow = orient(0.0, 0.0, [-0.4, 0.0], [-0.4, 0.0], 1.0, false).0;
        let wide = orient(0.0, 0.0, [-0.4, 0.0], [-0.4, 0.0], 12.0, false).0;
        assert!(wide < narrow && wide > 0.0);
    }

    #[test]
    fn an_about_turn_still_turns() {
        let (yaw, _) = orient(0.0, 0.0, [0.0, -0.4], [0.0, -0.4], 1.0, false);
        assert!(yaw.abs() > 0.0);
    }

    #[test]
    fn an_accelerating_assembler_pushes_away_from_a_wall() {
        assert_eq!(accelerate_direction(Dir::East, Axis::X, &|_| false), Dir::East);
        assert_eq!(accelerate_direction(Dir::East, Axis::X, &|d| d == Dir::East), Dir::West);
        assert_eq!(accelerate_to(Dir::West, 0.4), [-0.4, 0.0, 0.0]);
        assert!(is_moving([0.1, 0.0, 0.0]) && !is_moving([0.001, 0.0, 0.0]));
        assert_eq!(brake([1.6, 0.4, -3.2]), [0.1, 0.0, -0.2]);
    }

    #[test]
    fn carts_and_their_items_pair_up() {
        for (cart, item) in [
            ("minecraft:minecart", "create:minecart_contraption"),
            ("minecraft:furnace_minecart", "create:furnace_minecart_contraption"),
            ("minecraft:chest_minecart", "create:chest_minecart_contraption"),
        ] {
            assert_eq!(item_for_cart(cart), Some(item));
            assert_eq!(cart_for_item(item), Some(cart));
        }
        assert_eq!(item_for_cart("minecraft:hopper_minecart"), None);
        assert_eq!(cart_height(true), 0.5625);
        assert_eq!(cart_height(false), 0.0625);
    }
}
