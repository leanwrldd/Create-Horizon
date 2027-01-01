//! Which blocks have value boxes, and what each box is: the table of every `addBehaviours` that adds a
//! `FilteringBehaviour`, `ScrollValueBehaviour` or `ScrollOptionBehaviour` of Create's blocks that this port
//! has, with the slot, label, range, default and option list taken from them. The shared machinery
//! (`value_box`, `value_box_board`, the glue in `native/api/src/machines/value_box*.rs`) works on this table
//! alone, so a block is moved over by adding its row here.
//!
//! What is in Create 6.0.10 and not in the brief this was done from: the Brass Funnel has a filter slot but no
//! "mode" box (its `Mode` enum is its working state), the Mechanical Arm has one option box (the selection
//! mode) and no range, and the Sequenced Gearshift, the Display Link and the Stockpile Switch's thresholds are
//! screens (`SequencedGearshiftScreen`, `DisplayLinkScreen`, `ThresholdSwitchScreen`), not value boxes: only the
//! Stockpile Switch's filter slot is one. Those screens keep their stand-ins (see the README).

use super::value_box::{Props, Sides, Slot, Vec3};
use super::value_box_board::Behaviour;
use crate::Dir;

/// What a filter slot filters (`FilteringBehaviour.forRecipes`, `forFluids`): its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    Items,
    Recipes,
    Fluids,
    /// `RollerBlockEntity`'s filter: the block to pave with.
    Paving,
    /// `TrackObserverBlockEntity`'s filter: the cargo to look for.
    Cargo,
    /// `CreativeCrateBlockEntity`'s filter: the item it gives without end.
    Supply,
    /// `ContraptionControlsBlockEntity`'s filter: the kind of actor it switches.
    Actor,
    /// `FactoryPanelBehaviour`: the item a panel of a Factory Gauge watches; `gauge_box` words it.
    Panel,
    /// `TableClothFilteringBehaviour`: what an order at a Table Cloth's shop costs.
    Price,
}

impl FilterKind {
    /// `FilteringBehaviour.getLabel`.
    pub fn label(self) -> &'static str {
        match self {
            FilterKind::Items => "create.logistics.filter",
            FilterKind::Recipes => "create.logistics.recipe_filter",
            FilterKind::Fluids => "create.logistics.fluid_filter",
            FilterKind::Paving => super::roller::FILTER_LABEL,
            FilterKind::Cargo => "create.logistics.train_observer.cargo_filter",
            FilterKind::Supply => "create.logistics.creative_crate.supply",
            FilterKind::Actor => "create.contraptions.contoller.target",
            FilterKind::Panel => "create.factory_panel.new_factory_task",
            FilterKind::Price => "create.table_cloth.price_per_order",
        }
    }
}

/// What a box holds.
#[derive(Clone, Copy)]
pub enum Kind {
    /// A filter slot: an item to filter by (`Filter`), and, where `count` says so, an amount (`FilterAmount`,
    /// `UpTo`): `FilteringBehaviour.showCountWhen`.
    Filter { kind: FilterKind, count: fn(&Props) -> bool },
    /// A number or an option (`ScrollValue`).
    Value { label: &'static str, behaviour: Behaviour },
}

/// One value box of a block.
#[derive(Clone, Copy)]
pub struct BoxDef {
    /// `ValueSettingsBehaviour.netId`: 0 for a scroll value or option, 1 for a filter. Says which of a block's
    /// boxes a message is about.
    pub net_id: u8,
    pub slot: Slot,
    pub kind: Kind,
    /// `isActive` (`onlyActiveWhen`): whether the box is there at all in this state.
    pub active: fn(&Props) -> bool,
    /// `requiresWrench`: the box is there only for a player with a Wrench in hand.
    pub needs_wrench: bool,
}

impl BoxDef {
    /// The language key of the box's label.
    pub fn label(&self) -> &'static str {
        match self.kind {
            Kind::Filter { kind, .. } => kind.label(),
            Kind::Value { label, .. } => label,
        }
    }

    pub fn is_filter(&self) -> bool {
        matches!(self.kind, Kind::Filter { .. })
    }

    /// `FilteringBehaviour.isCountVisible` apart from the stack size: whether the box takes an amount.
    pub fn shows_count(&self, p: &Props) -> bool {
        match self.kind {
            Kind::Filter { count, .. } => count(p),
            Kind::Value { .. } => false,
        }
    }

    /// The board's behaviour for a box that opens one.
    pub fn behaviour(&self) -> Option<Behaviour> {
        match self.kind {
            Kind::Filter { kind: FilterKind::Panel, .. } => Some(Behaviour::Target),
            Kind::Filter { kind: FilterKind::Price, .. } => Some(Behaviour::Price),
            Kind::Filter { .. } => Some(Behaviour::Amount),
            Kind::Value { behaviour, .. } => Some(behaviour),
        }
    }
}

fn always(_: &Props) -> bool {
    true
}

fn never(_: &Props) -> bool {
    false
}

/// `SmartChuteBlockEntity.isExtracting`, which the glue works out (the block it pulls from is not a chute and
/// is not replaceable).
fn smart_chute_extracts(p: &Props) -> bool {
    p.flag("fact:extracting")
}

/// `FunnelBlockEntity.supportsAmountOnFilter`: an extracting funnel, or a belt funnel that pushes or that has a
/// belt under it.
fn funnel_supports_amount(p: &Props) -> bool {
    if p.block.ends_with("belt_funnel") {
        p.is("shape", "pushing") || p.flag("fact:belt_below")
    } else {
        p.flag("extracting")
    }
}

/// `BrassTunnelBlockEntity.hasDistributionBehaviour`, which the glue reads from the tunnel's flaps and joins.
fn tunnel_distributes(p: &Props) -> bool {
    p.flag("fact:distribution")
}

/// `BrassTunnelBlockEntity.SelectionMode`, by `INamedIconOptions.getTranslationKey`.
pub const TUNNEL_MODES: &[&str] = &[
    "create.tunnel.selection_mode.split",
    "create.tunnel.selection_mode.forced_split",
    "create.tunnel.selection_mode.round_robin",
    "create.tunnel.selection_mode.forced_round_robin",
    "create.tunnel.selection_mode.prefer_nearest",
    "create.tunnel.selection_mode.randomize",
    "create.tunnel.selection_mode.synchronize",
];

/// `ArmBlockEntity.SelectionMode`.
pub const ARM_MODES: &[&str] = &[
    "create.mechanical_arm.selection_mode.round_robin",
    "create.mechanical_arm.selection_mode.forced_round_robin",
    "create.mechanical_arm.selection_mode.prefer_first",
];

/// `CreativeMotorBlockEntity` and `SpeedControllerBlockEntity`: -256 to 256, 16 to start
/// (`MAX_SPEED`, `DEFAULT_SPEED`; the controller's maximum is the config's `maxRotationSpeed`, 256).
const SPEED: Behaviour = Behaviour::Kinetic { min: -256, max: 256, default: 16 };

const fn filter(slot: Slot, kind: FilterKind, count: fn(&Props) -> bool, active: fn(&Props) -> bool) -> BoxDef {
    BoxDef { net_id: 1, slot, kind: Kind::Filter { kind, count }, active, needs_wrench: false }
}

/// A scroll value or option that is always there.
const fn value(slot: Slot, label: &'static str, behaviour: Behaviour) -> BoxDef {
    BoxDef { net_id: 0, slot, kind: Kind::Value { label, behaviour }, active: always, needs_wrench: false }
}

static SMART_CHUTE: [BoxDef; 1] = [filter(Slot::SmartChute, FilterKind::Items, smart_chute_extracts, always)];
// `FunnelBlockEntity`: only the brass ones filter (`supportsFiltering`), so the andesite funnels have no row.
static BRASS_FUNNEL: [BoxDef; 1] = [filter(Slot::Funnel, FilterKind::Items, funnel_supports_amount, always)];
static BRASS_TUNNEL: [BoxDef; 2] = [
    // `BrassTunnelBlockEntity.selectionMode`: `ScrollOptionBehaviour`, active only with a distribution.
    BoxDef {
        net_id: 0,
        slot: Slot::BrassTunnelMode,
        kind: Kind::Value {
            label: "create.logistics.when_multiple_outputs_available",
            behaviour: Behaviour::Options { options: TUNNEL_MODES },
        },
        active: tunnel_distributes,
        needs_wrench: false,
    },
    // `BrassTunnelBlockEntity.filtering`: a `SidedFilteringBehaviour`, one filter for each open side.
    filter(Slot::BrassTunnelFilter, FilterKind::Items, never, always),
];
static SAW: [BoxDef; 1] = [filter(Slot::Saw, FilterKind::Recipes, never, always)];
static MOTOR: [BoxDef; 1] = [BoxDef {
    net_id: 0,
    slot: Slot::Motor,
    kind: Kind::Value { label: "create.kinetics.creative_motor.rotation_speed", behaviour: SPEED },
    active: always,
    needs_wrench: false,
}];
static SPEED_CONTROLLER: [BoxDef; 1] = [BoxDef {
    net_id: 0,
    slot: Slot::SpeedController,
    kind: Kind::Value { label: "create.kinetics.speed_controller.rotation_speed", behaviour: SPEED },
    active: always,
    needs_wrench: false,
}];
static ARM: [BoxDef; 1] = [BoxDef {
    net_id: 0,
    slot: Slot::Arm,
    kind: Kind::Value {
        label: "create.logistics.when_multiple_outputs_available",
        behaviour: Behaviour::Options { options: ARM_MODES },
    },
    active: always,
    needs_wrench: false,
}];
// `CartAssemblerBlockEntity.movementMode`: a `ScrollOptionBehaviour<CartMovementMode>`.
static CART_ASSEMBLER: [BoxDef; 1] = [BoxDef {
    net_id: 0,
    slot: Slot::CartAssembler,
    kind: Kind::Value {
        label: super::cart_assembler::MODE_LABEL,
        behaviour: Behaviour::Options { options: &super::cart_assembler::MODE_KEYS },
    },
    active: always,
    needs_wrench: false,
}];
static DEPLOYER: [BoxDef; 1] = [filter(Slot::Deployer, FilterKind::Items, never, always)];
static OBSERVER: [BoxDef; 1] = [filter(Slot::FilteredDetector { bottom: false }, FilterKind::Items, never, always)];
static STOCKPILE_SWITCH: [BoxDef; 1] =
    [filter(Slot::FilteredDetector { bottom: true }, FilterKind::Items, never, always)];
static SMART_FLUID_PIPE: [BoxDef; 1] = [filter(Slot::SmartPipe, FilterKind::Fluids, never, always)];
// `RollerBlockEntity.addBehaviours`: the paving filter (`RollerValueBox(3)`) and the mode (`RollerValueBox(-3)`), a
// `ScrollOptionBehaviour<RollingMode>`.
static ROLLER: [BoxDef; 2] = [
    filter(Slot::Roller { h_offset: 3 }, FilterKind::Paving, never, always),
    BoxDef {
        net_id: 0,
        slot: Slot::Roller { h_offset: -3 },
        kind: Kind::Value {
            label: super::roller::MODE_LABEL,
            behaviour: Behaviour::Options { options: &super::roller::MODE_KEYS },
        },
        active: always,
        needs_wrench: false,
    },
];

// `TrackObserverBlockEntity.addBehaviours`: the cargo filter (`logistics.train_observer.cargo_filter`), on top.
static TRACK_OBSERVER: [BoxDef; 1] = [filter(Slot::TrackObserver, FilterKind::Cargo, never, always)];
// `CreativeCrateBlockEntity.addBehaviours`.
static CREATIVE_CRATE: [BoxDef; 1] = [filter(Slot::CreativeCrate, FilterKind::Supply, never, always)];

// `BasinBlockEntity.addBehaviours`.
static BASIN: [BoxDef; 1] = [filter(Slot::Basin, FilterKind::Recipes, never, always)];
// `ContraptionControlsBlockEntity.addBehaviours`.
static CONTROLS: [BoxDef; 1] = [filter(Slot::Controls, FilterKind::Actor, never, always)];

// `ItemHatchBlockEntity.addBehaviours`.
static ITEM_HATCH: [BoxDef; 1] = [filter(Slot::Hatch, FilterKind::Items, never, always)];

// `TableClothBlockEntity.addBehaviours`: the price tag, only on a shop (`isActive`); it takes an amount once it has an item.
static PRICE_TAG: [BoxDef; 1] =
    [filter(Slot::PriceTag, FilterKind::Price, |p| p.flag("fact:priced"), |p| p.flag("fact:shop"))];

/// `FactoryPanelBlockEntity.addBehaviours`: a box for each panel that is there.
const fn panel(slot: u8, active: fn(&Props) -> bool) -> BoxDef {
    BoxDef { net_id: super::gauge_box::FIRST_NET_ID + slot, ..filter(Slot::Panel(slot), FilterKind::Panel, always, active) }
}
static FACTORY_GAUGE: [BoxDef; 4] = [
    panel(0, |p| p.flag("fact:panel_0")),
    panel(1, |p| p.flag("fact:panel_1")),
    panel(2, |p| p.flag("fact:panel_2")),
    panel(3, |p| p.flag("fact:panel_3")),
];

/// `WindmillBearingBlockEntity.RotationDirection` (the Steam Engine's too).
pub const DIRECTIONS: &[&str] = &["create.generic.clockwise", "create.generic.counter_clockwise"];

/// `ClockworkBearingBlockEntity.ClockHands`.
pub const CLOCK_HANDS: &[&str] = &[
    "create.contraptions.clockwork.hour_first",
    "create.contraptions.clockwork.minute_first",
    "create.contraptions.clockwork.hour_first_24",
];

/// `IControlContraption.RotationMode`.
pub const ROTATION_MODES: &[&str] = &[
    "create.contraptions.movement_mode.rotate_place",
    "create.contraptions.movement_mode.rotate_place_returned",
    "create.contraptions.movement_mode.rotate_never_place",
];

/// `IControlContraption.MovementMode`.
pub const MOVEMENT_MODES: &[&str] = &[
    "create.contraptions.movement_mode.move_place",
    "create.contraptions.movement_mode.move_place_returned",
    "create.contraptions.movement_mode.move_never_place",
];

static BEARING: [BoxDef; 1] = [value(
    Slot::Extender { shaft: false },
    "create.contraptions.movement_mode",
    Behaviour::Options { options: ROTATION_MODES },
)];
static PISTON: [BoxDef; 1] = [value(
    Slot::Extender { shaft: true },
    "create.contraptions.movement_mode",
    Behaviour::Options { options: MOVEMENT_MODES },
)];
// `PulleyBlockEntity.getMovementModeSlot`: on top.
static ROPE_PULLEY: [BoxDef; 1] = [value(
    Slot::Centered(Sides::Top),
    "create.contraptions.movement_mode",
    Behaviour::Options { options: MOVEMENT_MODES },
)];
// `WindmillBearingBlockEntity.movementDirection`, in place of the bearing's movement mode.
static WINDMILL: [BoxDef; 1] = [value(
    Slot::Extender { shaft: false },
    "create.contraptions.windmill.rotation_direction",
    Behaviour::Options { options: DIRECTIONS },
)];
static CLOCKWORK: [BoxDef; 1] = [value(
    Slot::Extender { shaft: false },
    "create.contraptions.clockwork.clock_hands",
    Behaviour::Options { options: CLOCK_HANDS },
)];
/// `SteamEngineBlockEntity.movementDirection.onlyActiveWhen`: no shaft, or one that nothing else turns.
fn engine_free(p: &Props) -> bool {
    !p.flag("fact:shaft_driven")
}
static STEAM_ENGINE: [BoxDef; 1] = [BoxDef {
    active: engine_free,
    ..value(
        Slot::SteamEngine,
        "create.contraptions.windmill.rotation_direction",
        Behaviour::Options { options: DIRECTIONS },
    )
}];
// `EjectorBlockEntity.maxStackSize`.
static EJECTOR: [BoxDef; 1] =
    [value(Slot::Ejector, "create.weighted_ejector.stack_size", Behaviour::Size { max: 64 })];
// `BrassDiodeBlockEntity.maxState`: the Pulse Timer starts at a second (`defaultValue`).
static BRASS_DIODE: [BoxDef; 1] =
    [value(Slot::BrassDiode, "create.logistics.redstone_interval", Behaviour::Interval { default: 2 })];
static PULSE_TIMER: [BoxDef; 1] =
    [value(Slot::BrassDiode, "create.logistics.redstone_interval", Behaviour::Interval { default: 20 })];
/// `ValveHandleBlockEntity.showValue`: not while it turns.
fn handle_rests(p: &Props) -> bool {
    !p.flag("fact:in_use")
}
static VALVE_HANDLE: [BoxDef; 1] = [BoxDef {
    active: handle_rests,
    ..value(Slot::ValveHandle, "create.kinetics.valve_handle.rotated_angle", Behaviour::Angle { default: 45 })
}];
// `ChassisBlockEntity.range`; `initialize` words a Radial Chassis' its own way.
const RANGE: Behaviour =
    Behaviour::Range { max: super::contraption::MAX_CHASSIS_RANGE, default: super::chassis::DEFAULT_RANGE };
static LINEAR_CHASSIS: [BoxDef; 1] =
    [BoxDef { needs_wrench: true, ..value(Slot::Centered(Sides::Any), "create.contraptions.chassis.range", RANGE) }];
static RADIAL_CHASSIS: [BoxDef; 1] =
    [BoxDef { needs_wrench: true, ..value(Slot::Centered(Sides::Any), "create.contraptions.chassis.radius", RANGE) }];

/// Every block with boxes, by one id of each kind.
const BLOCKS: &[&str] = &[
    "create:smart_chute",
    "create:brass_funnel",
    "create:brass_tunnel",
    "create:mechanical_saw",
    "create:creative_motor",
    "create:rotation_speed_controller",
    "create:mechanical_arm",
    "create:cart_assembler",
    "create:deployer",
    "create:content_observer",
    "create:stockpile_switch",
    "create:smart_fluid_pipe",
    "create:mechanical_roller",
    "create:track_observer",
    "create:creative_crate",
    "create:mechanical_bearing",
    "create:mechanical_piston",
    "create:rope_pulley",
    "create:windmill_bearing",
    "create:clockwork_bearing",
    "create:steam_engine",
    "create:weighted_ejector",
    "create:pulse_repeater",
    "create:pulse_timer",
    "create:copper_valve_handle",
    "create:linear_chassis",
    "create:radial_chassis",
    "create:factory_gauge",
    "create:item_hatch",
    "create:basin",
    "create:contraption_controls",
];

/// The language keys of every option a box here can show.
pub fn option_keys() -> impl Iterator<Item = &'static str> {
    BLOCKS.iter().flat_map(|block| boxes(block)).flat_map(|def| match def.kind {
        Kind::Value { behaviour: Behaviour::Options { options }, .. } => options,
        _ => &[],
    })
    .copied()
}

/// The value boxes of block `block`, none for a block without any.
pub fn boxes(block: &str) -> &'static [BoxDef] {
    match block {
        "create:smart_chute" => &SMART_CHUTE,
        "create:brass_funnel" | "create:brass_belt_funnel" => &BRASS_FUNNEL,
        "create:brass_tunnel" => &BRASS_TUNNEL,
        "create:mechanical_saw" => &SAW,
        "create:creative_motor" => &MOTOR,
        "create:rotation_speed_controller" => &SPEED_CONTROLLER,
        "create:mechanical_arm" => &ARM,
        "create:cart_assembler" => &CART_ASSEMBLER,
        "create:deployer" => &DEPLOYER,
        "create:content_observer" => &OBSERVER,
        "create:stockpile_switch" => &STOCKPILE_SWITCH,
        "create:smart_fluid_pipe" => &SMART_FLUID_PIPE,
        "create:mechanical_roller" => &ROLLER,
        "create:track_observer" => &TRACK_OBSERVER,
        "create:creative_crate" => &CREATIVE_CRATE,
        "create:mechanical_bearing" => &BEARING,
        "create:mechanical_piston" | "create:sticky_mechanical_piston" => &PISTON,
        "create:rope_pulley" => &ROPE_PULLEY,
        "create:windmill_bearing" => &WINDMILL,
        "create:clockwork_bearing" => &CLOCKWORK,
        "create:steam_engine" => &STEAM_ENGINE,
        "create:weighted_ejector" => &EJECTOR,
        "create:pulse_repeater" | "create:pulse_extender" => &BRASS_DIODE,
        "create:pulse_timer" => &PULSE_TIMER,
        "create:linear_chassis" | "create:secondary_linear_chassis" => &LINEAR_CHASSIS,
        "create:radial_chassis" => &RADIAL_CHASSIS,
        "create:factory_gauge" => &FACTORY_GAUGE,
        "create:item_hatch" => &ITEM_HATCH,
        "create:basin" => &BASIN,
        "create:contraption_controls" => &CONTROLS,
        // The copper one and the sixteen dyed ones.
        name if name.starts_with("create:") && name.ends_with("_valve_handle") => &VALVE_HANDLE,
        name if super::table_cloth::is_cloth(name) => &PRICE_TAG,
        _ => &[],
    }
}

/// Every block id that has a box, for the glue to test a looked-at block cheaply.
pub fn has_boxes(block: &str) -> bool {
    !boxes(block).is_empty()
}

/// The first of the block's boxes that `local_hit` (on the face `side`) lands on and that is active
/// (`ValueSettingsInputHandler.onBlockActivated`: the behaviours in order, the first that is active and hit). `wrench`:
/// the player holds one.
pub fn hit_box(block: &str, p: &Props, side: Dir, local_hit: Vec3, wrench: bool) -> Option<&'static BoxDef> {
    boxes(block)
        .iter()
        .find(|def| (def.active)(p) && (wrench || !def.needs_wrench) && def.slot.test_hit(p, side, local_hit))
}

/// The box a fake player's click on `side` goes to: the first that is active there, wherever the click landed.
pub fn side_box(block: &str, p: &Props, side: Dir, wrench: bool) -> Option<&'static BoxDef> {
    boxes(block).iter().find(|def| (def.active)(p) && (wrench || !def.needs_wrench) && def.slot.exists(p, side))
}

/// `BlockState.canBeReplaced` for the blocks that matter to `SmartChuteBlockEntity.isExtracting`: air, fluids and the
/// plants a placed block takes the place of. (Horizon can't ask a block this at run time; this is the list
/// of vanilla's `replaceable` blocks a chute can sit next to.)
pub fn is_replaceable(block: &str) -> bool {
    const BASE: &[&str] = &[
        "air", "cave_air", "void_air", "water", "lava", "short_grass", "tall_grass", "fern", "large_fern",
        "dead_bush", "vine", "seagrass", "tall_seagrass", "snow", "fire", "soul_fire", "light", "bubble_column",
        "glow_lichen", "hanging_roots",
    ];
    block.strip_prefix("minecraft:").is_some_and(|name| BASE.contains(&name))
}

/// The value a box starts with before anything is saved: `ScrollValueBehaviour`'s `value` (0 unless the block
/// sets it).
pub fn default_value(def: &BoxDef) -> i32 {
    match def.kind {
        Kind::Value {
            behaviour:
                Behaviour::Scroll { default, .. }
                | Behaviour::Kinetic { default, .. }
                | Behaviour::Interval { default }
                | Behaviour::Angle { default }
                | Behaviour::Range { default, .. },
            ..
        } => default,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props<'a>(block: &'a str, get: &'a dyn Fn(&str) -> Option<String>) -> Props<'a> {
        Props::new(block, get)
    }

    #[test]
    fn every_listed_block_has_boxes_and_others_none() {
        for block in [
            "create:smart_chute",
            "create:brass_funnel",
            "create:brass_belt_funnel",
            "create:brass_tunnel",
            "create:mechanical_saw",
            "create:creative_motor",
            "create:rotation_speed_controller",
            "create:mechanical_arm",
            "create:cart_assembler",
            "create:deployer",
            "create:content_observer",
            "create:stockpile_switch",
            "create:smart_fluid_pipe",
            "create:mechanical_roller",
            "create:track_observer",
            "create:creative_crate",
        ] {
            assert!(has_boxes(block), "{block}");
        }
        assert!(!has_boxes("create:andesite_funnel"));
        assert!(!has_boxes("create:shaft"));
    }

    #[test]
    fn a_basin_takes_its_recipe_filter_on_its_sides() {
        let none = |_: &str| None;
        let p = props("create:basin", &none);
        let hit = |side, at| hit_box("create:basin", &p, side, at, false).map(|def| def.label());
        assert_eq!(hit(Dir::South, [0.5, 0.75, 1.0]), Some("create.logistics.recipe_filter"));
        assert_eq!(hit(Dir::West, [0.0, 0.75, 0.5]), Some("create.logistics.recipe_filter"));
        assert_eq!(hit(Dir::South, [0.5, 0.3, 1.0]), None);
        assert_eq!(hit(Dir::Up, [0.5, 1.0, 0.5]), None);
    }

    #[test]
    fn contraption_controls_take_their_filter_on_the_slope() {
        let south = |key: &str| (key == "facing").then(|| "south".to_owned());
        let p = props("create:contraption_controls", &south);
        assert!(hit_box("create:contraption_controls", &p, Dir::Up, [0.5, 0.875, 0.34], false).is_some());
        assert!(hit_box("create:contraption_controls", &p, Dir::Up, [0.5, 0.875, 0.8], false).is_none());
        let north = |key: &str| (key == "facing").then(|| "north".to_owned());
        let at = Slot::Controls.offset(&props("create:contraption_controls", &north), Dir::Up).expect("a place");
        assert!((at[2] - 10.5 / 16.0).abs() < 1e-6, "{at:?}");
    }

    #[test]
    fn the_item_hatch_takes_its_filter_under_the_lid() {
        // Facing south, the hatch is on the south wall and its lid slopes north, towards the player.
        let south = |key: &str| (key == "facing").then(|| "south".to_owned());
        let p = props("create:item_hatch", &south);
        let hit = |at| hit_box("create:item_hatch", &p, Dir::North, at, false).is_some();
        assert!(hit([0.5, 0.25, 0.6375]) && !hit([0.5, 0.8, 0.875]) && !hit([0.2, 0.25, 0.6375]));
        let east = |key: &str| (key == "facing").then(|| "east".to_owned());
        let at = Slot::Hatch.offset(&props("create:item_hatch", &east), Dir::West).expect("a place");
        assert!((at[0] - 9.5 / 16.0).abs() < 1e-6 && (at[2] - 0.5).abs() < 1e-6, "{at:?}");
    }

    #[test]
    fn the_creative_crate_takes_its_item_in_the_middle_of_its_lid() {
        let none = |_: &str| None;
        let p = props("create:creative_crate", &none);
        let hit = |at| hit_box("create:creative_crate", &p, Dir::Up, at, false);
        let def = hit([0.5, 0.875, 0.5]).expect("the slot");
        assert_eq!(def.label(), "create.logistics.creative_crate.supply");
        assert!(def.is_filter() && !def.shows_count(&p));
        // The rest of the lid, and the sides, let a block be placed against the crate.
        assert!(hit([0.1, 0.875, 0.1]).is_none());
        assert!(hit_box("create:creative_crate", &p, Dir::North, [0.5, 0.5, 0.0625], false).is_none());
    }

    #[test]
    fn a_gauge_has_a_box_on_each_panel_that_is_there() {
        // On the south face of a wall, with a panel at the lower left alone.
        let get = |key: &str| match key {
            "face" => Some("wall".to_owned()),
            "facing" => Some("south".to_owned()),
            "fact:panel_2" => Some("true".to_owned()),
            _ => None,
        };
        let p = props("create:factory_gauge", &get);
        let at = boxes("create:factory_gauge")[2].slot.offset(&p, Dir::Up).unwrap();
        assert!((at[2] - 1.5 / 16.0).abs() < 1e-9, "on the wall: {at:?}");
        let def = hit_box("create:factory_gauge", &p, Dir::South, at, false).expect("the panel");
        assert_eq!((def.net_id, def.behaviour()), (4, Some(Behaviour::Target)));
        // The three others have none, and neither has the panel's corner.
        for (i, def) in boxes("create:factory_gauge").iter().enumerate().filter(|(i, _)| *i != 2) {
            let at = def.slot.offset(&p, Dir::Up).unwrap();
            assert!(hit_box("create:factory_gauge", &p, Dir::South, at, false).is_none(), "{i}");
        }
        assert!(hit_box("create:factory_gauge", &p, Dir::South, [at[0] - 0.24, at[1] - 0.24, at[2]], false).is_none());
        // It faces out of the wall: the box's front is further south.
        let pose = def.slot.pose(&p, Dir::South).unwrap();
        assert!(pose.front(0.5)[2] > at[2] + 0.2);
        // And reads upright.
        assert!(pose.apply([0.0, 0.5, 0.0])[1] > at[1] + 0.2);
    }

    #[test]
    fn a_shop_has_its_price_tag_down_its_front_or_on_its_edge() {
        let shop = |facing: &'static str, occluded: bool, priced: bool| {
            move |key: &str| match key {
                "fact:shop" => Some("true".to_owned()),
                "fact:priced" => Some(priced.to_string()),
                "fact:side_occluded" => Some(occluded.to_string()),
                "fact:shop_facing" => Some(facing.to_owned()),
                _ => None,
            }
        };
        let block = "create:red_table_cloth";
        let get = shop("south", false, true);
        let p = props(block, &get);
        let def = &boxes(block)[0];
        assert_eq!((def.label(), def.behaviour()), ("create.table_cloth.price_per_order", Some(Behaviour::Price)));
        assert!(def.shows_count(&p));
        let at = def.slot.offset(&p, Dir::Up).unwrap();
        assert!((at[0] - 12.0 / 16.0).abs() < 1e-9 && (at[1] + 2.75 / 16.0).abs() < 1e-9 && (at[2] - 16.75 / 16.0).abs() < 1e-9);
        assert!(hit_box(block, &p, Dir::South, [0.75, -0.17, 17.0 / 16.0], false).is_some());
        assert!(hit_box(block, &p, Dir::Up, [0.5, 0.0625, 0.5], false).is_none());
        // It faces out of the front, upright.
        let pose = def.slot.pose(&p, Dir::Up).unwrap();
        assert!(pose.front(0.5)[2] > at[2] + 0.2 && pose.apply([0.0, 0.5, 0.0])[1] > at[1] + 0.2);
        // Turned to the west it is on the west side, and with that side covered it lies on top, facing up.
        let get = shop("west", false, false);
        let p = props(block, &get);
        assert!(def.slot.offset(&p, Dir::Up).unwrap()[0] < 0.0 && !def.shows_count(&p));
        let get = shop("west", true, false);
        let p = props(block, &get);
        let at = def.slot.offset(&p, Dir::Up).unwrap();
        assert!((at[0] - 0.75 / 16.0).abs() < 1e-9 && (at[2] - 0.5).abs() < 1e-9);
        assert!(def.slot.pose(&p, Dir::Up).unwrap().front(0.5)[1] > at[1] + 0.2);
        // A cloth that sells nothing has no tag.
        let none = |_: &str| None;
        assert!(!(def.active)(&props(block, &none)));
    }

    #[test]
    fn the_cart_assembler_has_a_mode_box_across_its_rail() {
        let defs = boxes("create:cart_assembler");
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].label(), "create.contraptions.cart_movement_mode");
        let Kind::Value { behaviour: Behaviour::Options { options }, .. } = defs[0].kind else {
            panic!("an option box")
        };
        assert_eq!(options.len(), 3);
        assert_eq!(options[2], "create.contraptions.cart_movement_mode.rotation_locked");
        let get = |key: &str| (key == "shape").then(|| "east_west".to_owned());
        let p = props("create:cart_assembler", &get);
        let slot = defs[0].slot;
        assert!(slot.side_active(&p, Dir::North));
        assert!(!slot.side_active(&p, Dir::East));
        assert!(!slot.side_active(&p, Dir::Up));
        // Half a block out of the face, 7 pixels up.
        let at = slot.offset(&p, Dir::North).unwrap();
        assert!((at[1] - 7.0 / 16.0).abs() < 1e-9);
        assert!(at[2] < 0.0, "outside the block");
    }

    #[test]
    fn the_motor_and_the_controller_start_at_16_and_go_to_256() {
        let get = |_: &str| None;
        let p = props("create:creative_motor", &get);
        let def = &boxes("create:creative_motor")[0];
        assert_eq!(default_value(def), 16);
        assert!(!def.is_filter());
        assert_eq!(def.label(), "create.kinetics.creative_motor.rotation_speed");
        let Kind::Value { behaviour: Behaviour::Kinetic { min, max, .. }, .. } = def.kind else {
            panic!("a kinetic value")
        };
        assert_eq!((min, max), (-256, 256));
        assert_eq!(
            boxes("create:rotation_speed_controller")[0].label(),
            "create.kinetics.speed_controller.rotation_speed"
        );
        assert!(!def.shows_count(&p));
    }

    #[test]
    fn the_roller_has_a_paving_filter_and_a_three_option_mode() {
        let defs = boxes("create:mechanical_roller");
        assert_eq!(defs.len(), 2);
        assert!(defs[0].is_filter());
        assert_eq!(defs[0].net_id, 1);
        assert_eq!(defs[0].label(), "create.contraptions.mechanical_roller.pave_material");
        assert_eq!(defs[1].net_id, 0);
        assert_eq!(defs[1].label(), "create.contraptions.roller_mode");
        let Kind::Value { behaviour: Behaviour::Options { options }, .. } = defs[1].kind else {
            panic!("an option box")
        };
        assert_eq!(options.len(), 3);
        // The filter shows no amount.
        let get = |_: &str| None;
        assert!(!defs[0].shows_count(&props("create:mechanical_roller", &get)));
    }

    #[test]
    fn the_roller_boxes_are_hit_on_top_whatever_face_the_ray_names() {
        let get = |key: &str| (key == "facing").then(|| "north".to_owned());
        let p = props("create:mechanical_roller", &get);
        let filter = hit_box("create:mechanical_roller", &p, Dir::Up, [11.0 / 16.0, 15.5 / 16.0, 11.0 / 16.0], false).unwrap();
        assert_eq!(filter.net_id, 1);
        let mode = hit_box("create:mechanical_roller", &p, Dir::Up, [5.0 / 16.0, 15.5 / 16.0, 11.0 / 16.0], false).unwrap();
        assert_eq!(mode.net_id, 0);
        assert!(hit_box("create:mechanical_roller", &p, Dir::Up, [0.5, 15.5 / 16.0, 0.5], false).is_none());
    }

    #[test]
    fn the_option_lists_are_createss_in_order() {
        assert_eq!(TUNNEL_MODES.len(), 7);
        assert_eq!(TUNNEL_MODES[6], "create.tunnel.selection_mode.synchronize");
        assert_eq!(ARM_MODES.len(), 3);
        assert_eq!(ARM_MODES[2], "create.mechanical_arm.selection_mode.prefer_first");
    }

    #[test]
    fn a_funnel_takes_an_amount_when_it_extracts_or_pushes() {
        let state = |extracting: bool, shape: &'static str, belt: bool| {
            move |key: &str| match key {
                "extracting" => Some(extracting.to_string()),
                "shape" => Some(shape.to_owned()),
                "fact:belt_below" => Some(belt.to_string()),
                _ => None,
            }
        };
        let def = &boxes("create:brass_funnel")[0];
        let get = state(true, "retracted", false);
        assert!(def.shows_count(&props("create:brass_funnel", &get)));
        let get = state(false, "retracted", false);
        assert!(!def.shows_count(&props("create:brass_funnel", &get)));
        let get = state(false, "pushing", false);
        assert!(def.shows_count(&props("create:brass_belt_funnel", &get)));
        let get = state(false, "retracted", true);
        assert!(def.shows_count(&props("create:brass_belt_funnel", &get)));
        let get = state(false, "retracted", false);
        assert!(!def.shows_count(&props("create:brass_belt_funnel", &get)));
    }

    #[test]
    fn the_first_box_hit_wins() {
        // A Brass Tunnel with an opening on the south: the mode box on top, the filter on the south face.
        let get = |key: &str| match key {
            "fact:side_south" => Some("true".to_owned()),
            "fact:distribution" => Some("true".to_owned()),
            _ => None,
        };
        let p = props("create:brass_tunnel", &get);
        let top = hit_box("create:brass_tunnel", &p, Dir::Up, [0.5, 1.0, 0.5], false).unwrap();
        assert_eq!(top.net_id, 0);
        let south = hit_box("create:brass_tunnel", &p, Dir::South, [0.5, 13.0 / 16.0, 1.0], false).unwrap();
        assert_eq!(south.net_id, 1);
        // No opening on the west: no filter box there.
        assert!(hit_box("create:brass_tunnel", &p, Dir::West, [0.0, 13.0 / 16.0, 0.5], false).is_none());
        // Without a distribution the mode box is inactive.
        let none = |_: &str| None;
        let p = props("create:brass_tunnel", &none);
        assert!(hit_box("create:brass_tunnel", &p, Dir::Up, [0.5, 1.0, 0.5], false).is_none());
    }

    #[test]
    fn air_and_plants_are_replaceable_and_chests_are_not() {
        assert!(is_replaceable("minecraft:air"));
        assert!(is_replaceable("minecraft:water"));
        assert!(is_replaceable("minecraft:short_grass"));
        assert!(!is_replaceable("minecraft:chest"));
        assert!(!is_replaceable("create:chute"));
    }

    #[test]
    fn a_smart_chute_shows_its_amount_only_when_it_pulls() {
        let def = &boxes("create:smart_chute")[0];
        let yes = |key: &str| (key == "fact:extracting").then(|| "true".to_owned());
        assert!(def.shows_count(&props("create:smart_chute", &yes)));
        let no = |_: &str| None;
        assert!(!def.shows_count(&props("create:smart_chute", &no)));
    }

    fn props_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn a_bearing_shows_its_option_on_the_four_sides_near_the_front() {
        let get = props_of(&[("facing", "up")]);
        let p = Props::new("create:windmill_bearing", &get);
        // Two pixels back from the centre, away from the way it faces.
        let def = hit_box("create:windmill_bearing", &p, Dir::South, [0.5, 6.0 / 16.0, 15.5 / 16.0], false).unwrap();
        assert_eq!(def.label(), "create.contraptions.windmill.rotation_direction");
        assert!(hit_box("create:windmill_bearing", &p, Dir::Up, [0.5, 1.0, 0.5], false).is_none());
    }

    #[test]
    fn a_chassis_box_wants_a_wrench() {
        let get = props_of(&[("axis", "y")]);
        let p = Props::new("create:linear_chassis", &get);
        let at = [0.5, 0.5, 15.5 / 16.0];
        assert!(hit_box("create:linear_chassis", &p, Dir::South, at, false).is_none());
        assert!(hit_box("create:linear_chassis", &p, Dir::South, at, true).is_some());
    }

    #[test]
    fn a_resting_valve_handle_has_its_box_in_front() {
        let get = props_of(&[("facing", "north")]);
        let p = Props::new("create:red_valve_handle", &get);
        assert!(hit_box("create:red_valve_handle", &p, Dir::North, [0.5, 0.5, 11.5 / 16.0], false).is_some());
        assert!(hit_box("create:red_valve_handle", &p, Dir::South, [0.5, 0.5, 11.5 / 16.0], false).is_none());
        let get = props_of(&[("facing", "north"), ("fact:in_use", "true")]);
        let p = Props::new("create:red_valve_handle", &get);
        assert!(hit_box("create:red_valve_handle", &p, Dir::North, [0.5, 0.5, 11.5 / 16.0], false).is_none());
    }

    #[test]
    fn an_ejector_shows_its_box_on_top_only_with_the_lid_up() {
        let get = props_of(&[("facing", "north")]);
        let p = Props::new("create:weighted_ejector", &get);
        let def = &boxes("create:weighted_ejector")[0];
        assert!(def.slot.exists(&p, Dir::North) && def.slot.exists(&p, Dir::South));
        assert!(!def.slot.exists(&p, Dir::East) && !def.slot.exists(&p, Dir::Up));
        let get = props_of(&[("facing", "north"), ("fact:lid_up", "true")]);
        assert!(def.slot.exists(&Props::new("create:weighted_ejector", &get), Dir::Up));
    }

    #[test]
    fn a_steam_engine_shows_its_box_on_two_opposite_sides() {
        let def = &boxes("create:steam_engine")[0];
        for (face, facing, sides) in [
            ("wall", "north", [Dir::West, Dir::East]),
            ("wall", "east", [Dir::North, Dir::South]),
            ("floor", "north", [Dir::West, Dir::East]),
            ("floor", "east", [Dir::North, Dir::South]),
            ("ceiling", "north", [Dir::West, Dir::East]),
        ] {
            let get = |key: &str| match key {
                "face" => Some(face.to_owned()),
                "facing" => Some(facing.to_owned()),
                _ => None,
            };
            let p = Props::new("create:steam_engine", &get);
            for side in Dir::ALL {
                assert_eq!(def.slot.exists(&p, side), sides.contains(&side), "{face} {facing} {side:?}");
                if sides.contains(&side) {
                    // The box lies on the side it is shown on.
                    let at = def.slot.pose(&p, side).unwrap().offset;
                    let n = side.normal();
                    let out: f64 = (0..3).map(|i| (at[i] - 0.5) * f64::from(n[i])).sum();
                    assert!(out > 0.3, "{face} {facing} {side:?} {at:?}");
                }
            }
        }
    }
}
