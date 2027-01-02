//! Create for Horizon, rewritten in Rust: the hooks that put `create-kinetics` in the game.
//!
//! Each kinetic block has a block entity. On the server its tick reports the block to the
//! mod's table of networks and reads back its speed; the table is solved at the start of a
//! server tick whenever a block appeared, changed or went away. Clients get the speed in the
//! block entity's update tag and draw the block turning.

//!
//! The blocks of the first slices (the kinetics core, the depot, the belt, the press) are handled
//! by [`Core`] here. Every later machine is a module of its own under `machines/`, a `Hooks` of
//! its own. The Ponder viewer is under `ponder/`. `forward.rs` hands each hook to the modules.

mod belt;
mod compat;
mod connected_textures;
mod depot;
mod draw;
mod forward;
pub(crate) mod kinetic;
mod line_up;
mod machines;
mod parts;
mod parts_gen;
mod ponder;
mod press;
pub(crate) mod recipes;
mod sand_paper_hand;
pub(crate) mod signals;
pub mod solid;
pub(crate) mod util;

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use create_kinetics::rules::advancements::{HAND_CRANK, LAVA_WHEEL, WATER_WHEEL};
use create_kinetics::generators::{
    CRANK_CAPACITY, CRANK_EXHAUSTION, CRANK_TICKS, WHEEL_CAPACITY, crank_speed,
    wheel_score, wheel_speed,
};
use create_kinetics::rules::line_up as rules;
use create_kinetics::{Axis, Dir, Kind, Networks, Node};
use crate::compat::{
    BlockEntityContainerEvent, BlockEntityEvent, ContainerAcceptsEvent, BlockEntityRenderBoundingBoxEvent, DestroyBlockEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound, Direction,
    EquipmentSlot, Flow, Hooks, Host, LevelHost, ModContainer,
    RightClickBlockEvent, ServerTickEvent, ServerTickPhase, StandaloneModelsEvent,
    StateForPlacementEvent, Tag, UseItemOnEvent,
};

pub(crate) fn create_hooks() -> Box<dyn Hooks> {
    let mut modules: Vec<Box<dyn Hooks>> = vec![Box::new(Core)];
    modules.extend(machines::all());
    modules.push(Box::new(ponder::Ponder::default()));
    Box::new(forward::Create { modules })
}

/// Every kinetic block the server ticks, whichever module it belongs to.
static NETWORKS: LazyLock<Mutex<Networks>> = LazyLock::new(Mutex::default);

/// The table, never held across a call into the game: a block breaking runs hooks again.
pub(crate) fn networks() -> MutexGuard<'static, Networks> {
    NETWORKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The block entity's speed in RPM, saved and sent to clients.
const SPEED: &str = "Speed";
/// The speed a Creative Motor makes, saved with it.
/// `CreativeMotorBlockEntity` saved its speed as the scroll value (`ScrollValueBehaviour.write`); the older
/// `GeneratedSpeed` of this port is still read.
const SCROLL_VALUE: &str = "ScrollValue";
const GENERATED: &str = "GeneratedSpeed";
/// Create's default for a Creative Motor.
const MOTOR_DEFAULT: f32 = 16.0;
/// Stress units a Creative Motor gives per RPM (Create's `creativeMotor` capacity).
const MOTOR_CAPACITY: f32 = 16384.0;
const WRENCH: &str = "create:wrench";
/// Ticks a Hand Crank keeps turning, counting down from each click.
const IN_USE: &str = "InUse";
/// Whether the last click on a Hand Crank was made sneaking: it turns backwards.
const BACKWARDS: &str = "Backwards";
const SURVIVAL: i32 = 0;
const CREATIVE: i32 = 1;
const SPECTATOR: i32 = 3;

/// Which of the mod's kinetic blocks `id` (`create:shaft`) is, without its state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Shaft,
    Cogwheel,
    LargeCogwheel,
    Gearbox,
    Motor,
    HandCrank,
    WaterWheel,
    Press,
}

impl Block {
    fn of(id: &str) -> Option<Self> {
        Some(match id.strip_prefix("create:")? {
            "shaft" => Block::Shaft,
            "cogwheel" => Block::Cogwheel,
            "large_cogwheel" => Block::LargeCogwheel,
            "gearbox" => Block::Gearbox,
            "creative_motor" => Block::Motor,
            "hand_crank" => Block::HandCrank,
            "water_wheel" => Block::WaterWheel,
            "mechanical_press" => Block::Press,
            _ => return None,
        })
    }

    /// The block with its state: `property` reads one of the state's properties.
    fn kind<'a>(self, property: impl Fn(&str) -> Option<&'a str>) -> Option<Kind> {
        let axis = || property("axis").and_then(Axis::from_name);
        Some(match self {
            Block::Shaft => Kind::Shaft(axis()?),
            Block::Cogwheel => Kind::Cogwheel(axis()?),
            Block::LargeCogwheel => Kind::LargeCogwheel(axis()?),
            Block::Gearbox => Kind::Gearbox(axis()?),
            Block::Motor => Kind::Motor(property("facing").and_then(Dir::from_name)?),
            Block::HandCrank => Kind::Crank(property("facing").and_then(Dir::from_name)?),
            Block::WaterWheel => Kind::WaterWheel(axis()?),
            Block::Press => press::kind(property("facing").and_then(Dir::from_name)?),
        })
    }
}

fn int<K: Ord + for<'a> From<&'a str>>(nbt: &BTreeMap<K, Tag>, key: &str) -> i32 {
    match nbt.get(&K::from(key)) {
        Some(Tag::Int(value)) => *value,
        Some(Tag::Byte(value)) => i32::from(*value),
        _ => 0,
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// A compound's float, whatever its key type is called.
fn float<K: Ord + for<'a> From<&'a str>>(nbt: &BTreeMap<K, Tag>, key: &str) -> Option<f32> {
    match nbt.get(&K::from(key))? {
        Tag::Float(bits) => Some(f32::from_bits(*bits)),
        _ => None,
    }
}

fn set_float(nbt: &mut Compound, key: &str, value: f32) {
    nbt.insert(key.into(), Tag::Float(value.to_bits()));
}

fn dir(direction: Direction) -> Dir {
    match direction {
        Direction::Down => Dir::Down,
        Direction::Up => Dir::Up,
        Direction::North => Dir::North,
        Direction::South => Dir::South,
        Direction::West => Dir::West,
        Direction::East => Dir::East,
    }
}

/// The first slices: shafts, cogwheels, the gearbox, the generators, the depot, the belt and the
/// press.
struct Core;

impl Core {
    fn networks(&self) -> MutexGuard<'static, Networks> {
        networks()
    }

    fn draw_entity(
        host: &dyn Host,
        draw: &mut crate::compat::BlockEntityDraw,
        name: &str,
        pos: [i32; 3],
        state: BlockStateId,
        entity: &crate::compat::ModBlockEntity,
    ) {
        if name == depot::ID {
            depot::draw(host, draw, entity);
            return;
        }
        if name == belt::ID {
            let facing = host.block_state_property(state, "facing").and_then(Dir::from_name);
            let part = host
                .block_state_property(state, "part")
                .and_then(create_kinetics::belt::Part::from_name);
            let slope = host
                .block_state_property(state, "slope")
                .and_then(create_kinetics::belt::Slope::from_name);
            if let (Some(facing), Some(slope), Some(part)) = (facing, slope, part) {
                belt::draw(host, draw, facing, slope, part, entity);
            }
            return;
        }
        let Some(block) = Block::of(name) else {
            return;
        };
        if block == Block::Press {
            if let Some(facing) = host
                .block_state_property(state, "facing")
                .and_then(Dir::from_name)
            {
                press::draw(host, draw, pos, facing, &entity.nbt);
            }
            return;
        }
        let Some(kind) = block.kind(|key| host.block_state_property(state, key)) else {
            return;
        };
        let speed = float(&entity.nbt, SPEED).unwrap_or(0.0);
        let material = match entity.nbt.get(&"Material".into()) {
            Some(Tag::String(id)) => Some(id.to_string_lossy()),
            _ => None,
        };
        draw::block(host, draw, kind, pos, speed, float(&entity.nbt, ponder::ANGLE), material.as_deref());
    }
}

impl Hooks for Core {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(draw::MODELS.map(str::to_owned));
        event.models.extend(create_kinetics::rules::wheel_material::models(draw::WHEEL));
        event.models.extend(press::MODELS.map(str::to_owned));
        event.models.extend(belt::models());
    }

    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        if event.block == depot::ID {
            return Some((depot::ID.to_owned(), Compound::new()));
        }
        if event.block == belt::ID {
            return Some(belt::new_entity());
        }
        let block = Block::of(event.block)?;
        let mut nbt = Compound::new();
        set_float(&mut nbt, SPEED, 0.0);
        match block {
            Block::Motor => {
                nbt.insert(SCROLL_VALUE.into(), Tag::Int(MOTOR_DEFAULT as i32));
            }
            Block::HandCrank => {
                nbt.insert(IN_USE.into(), Tag::Int(0));
                nbt.insert(BACKWARDS.into(), Tag::Byte(0));
            }
            Block::Press => press::new_entity(&mut nbt),
            _ => {}
        }
        Some((event.block.to_owned(), nbt))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if Block::of(event.block).is_some() || event.block == depot::ID || event.block == belt::ID {
            event.ticks = true;
        }
    }

    fn block_entity_render_bounding_box(
        &self,
        host: &dyn Host,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        if event.block == belt::ID
            && let Some(facing) = host
                .block_state_property(event.state, "facing")
                .and_then(Dir::from_name)
            && let Some(slope) = host
                .block_state_property(event.state, "slope")
                .and_then(create_kinetics::belt::Slope::from_name)
        {
            belt::bounds(facing, slope, event.entity, event.bounds);
        }
    }

    /// A player breaking a belt block: its items drop first (`BeltBlock.spawnAfterBreak`).
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        belt::destroyed(host, event.pos);
        Flow::Continue
    }

    fn block_entity_container(
        &self,
        _: &dyn Host,
        event: &mut BlockEntityContainerEvent<'_>,
    ) -> Option<ModContainer> {
        depot::container(event.block)
    }

    /// `DepotItemHandler.insertItem`: only into the empty depot's first slot.
    fn container_accepts(&self, _: &dyn Host, event: &mut ContainerAcceptsEvent<'_>) -> Flow {
        depot::container_accepts(event)
    }

    fn server_tick(&self, _: &mut dyn Host, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickStart {
            world_running: true,
        } = event.phase
        {
            self.networks().advance();
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id == depot::ID {
            depot::tick(host, event.pos, event.entity);
            return;
        }
        if event.entity.id == belt::ID {
            belt::tick(host, event.pos, event.entity, &NETWORKS);
            return;
        }
        let Some(block) = Block::of(&event.entity.id) else {
            return;
        };
        let pos = event.pos;
        let (axis, facing) = (
            host.block_property(pos, "axis"),
            host.block_property(pos, "facing"),
        );
        let property = |key: &str| match key {
            "axis" => axis.as_deref(),
            "facing" => facing.as_deref(),
            _ => None,
        };
        let Some(kind) = block.kind(property) else {
            return;
        };
        let mut node = match (block, facing.as_deref().and_then(Dir::from_name)) {
            (Block::Press, Some(facing)) => press::node(facing),
            _ => Node::passive(kind),
        };
        match kind {
            Kind::Motor(_) => {
                node.generated = if util::has(&event.entity.nbt, SCROLL_VALUE) {
                    int(&event.entity.nbt, SCROLL_VALUE) as f32
                } else {
                    float(&event.entity.nbt, GENERATED).unwrap_or(MOTOR_DEFAULT)
                };
                node.capacity = MOTOR_CAPACITY;
            }
            Kind::Crank(facing) => {
                let left = int(&event.entity.nbt, IN_USE);
                let backwards = int(&event.entity.nbt, BACKWARDS) != 0;
                node.generated = crank_speed(left, backwards, facing);
                node.capacity = CRANK_CAPACITY;
                // `HandCrankBlockEntity.tickAudio`.
                if let Some((volume, pitch)) =
                    create_kinetics::rules::sound_entries::crank_sound(left, util::game_time(host))
                {
                    util::create_sound_at(host, "cranking", pos, volume, pitch);
                }
                // Only written while it counts down: any write marks the entity changed.
                if left > 0 {
                    event.entity.nbt.insert(IN_USE.into(), Tag::Int(left - 1));
                }
            }
            Kind::WaterWheel(axis) => {
                let dimension = host.dimension();
                let score = wheel_score(axis, |offset| {
                    let at = add(pos, offset);
                    // A bubble column pushes straight up, or down over magma
                    // (`WaterWheelBlockEntity.getFlowVectorAtPosition`).
                    if host.block(at) == "minecraft:bubble_column" {
                        let down = host.block_property(at, "drag").as_deref() == Some("true");
                        return [0.0, if down { -1.0 } else { 1.0 }, 0.0];
                    }
                    host.fluid_flow(dimension, at).unwrap_or([0.0; 3])
                });
                node.generated = wheel_speed(score);
                if score != 0 {
                    let lava = machines::large_water_wheel::lava_near(host, axis, pos, false);
                    machines::advancements::award(host, pos, if lava { LAVA_WHEEL } else { WATER_WHEEL });
                }
                node.capacity = WHEEL_CAPACITY;
            }
            _ => {}
        }
        let generated = node.generated;
        let (speed, breaks) = self.networks().report(host.dimension(), pos, node);
        if breaks {
            // As Create's blocks do when their network asks them for two speeds at once.
            host.destroy_block(pos, None, false);
            return;
        }
        // Compared first: writing to a block entity, even the same value, counts as a change.
        let before = float(&event.entity.nbt, SPEED).unwrap_or(0.0);
        let was_over = util::boolean(&event.entity.nbt, kinetic::OVERSTRESSED);
        let speed_changed = float(&event.entity.nbt, SPEED) != Some(speed);
        if speed_changed {
            set_float(&mut event.entity.nbt, SPEED, speed);
        }
        let (over, theory) = kinetic::stress_at(host, pos);
        let mut sync = speed_changed | kinetic::note_stress(&mut event.entity.nbt, over, theory);
        machines::fx::note_kinetic(host, pos, generated, (before, speed), (was_over, over), theory);
        if block == Block::Press {
            sync |= press::tick(host, pos, event.entity, speed, speed_changed);
        }
        if sync {
            host.block_entity_sync(pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        if event.entity.id == depot::ID {
            return Some(depot::update_tag(event.entity));
        }
        if event.entity.id == belt::ID {
            return Some(belt::update_tag(event.entity));
        }
        let block = Block::of(&event.entity.id)?;
        let mut tag = Compound::new();
        set_float(
            &mut tag,
            SPEED,
            float(&event.entity.nbt, SPEED).unwrap_or(0.0),
        );
        kinetic::copy_stress(&event.entity.nbt, &mut tag);
        if block == Block::Press {
            press::update_tag(&event.entity.nbt, &mut tag);
        }
        // A bracket on a shaft or a cogwheel (`BracketedBlockEntityBehaviour`).
        if matches!(block, Block::Shaft | Block::Cogwheel | Block::LargeCogwheel) {
            util::copy_bracket(&mut tag, &event.entity.nbt);
        }
        // The wood a Water Wheel is made of (`WaterWheelBlockEntity.write`).
        if block == Block::WaterWheel
            && let Some(material) = util::get(&event.entity.nbt, machines::large_water_wheel::MATERIAL)
        {
            tag.insert(machines::large_water_wheel::MATERIAL.into(), material.clone());
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        // A Ponder scene's stand-in is a belt by its state only: `ponder` draws what it stands for.
        if ponder::is_stand_in(&event.entity.nbt) {
            return;
        }
        Self::draw_entity(host, event.draw, event.block, event.pos, event.state, event.entity);
    }

    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        let block = Block::of(&context.item)?;
        let it = line_up::Placing::of(event);
        let (key, value) = match block {
            // The shaft points out of the face clicked, as a log does.
            Block::Shaft | Block::Cogwheel | Block::LargeCogwheel | Block::Gearbox => {
                ("axis", dir(context.face).axis().name())
            }
            Block::HandCrank => ("facing", rules::crank(it.clicked, it.stance.sneaking, it.shaft()).name()),
            Block::Press => ("facing", rules::press(it.stance, it.shaft()).name()),
            // `WaterWheelBlock` is a `DirectionalKineticBlock`.
            Block::WaterWheel => ("axis", rules::directional(it.stance, it.shaft()).axis().name()),
            Block::Motor => ("facing", rules::motor(it.stance, it.shaft()).name()),
        };
        level.state_with_property(event.state, key, value).map(Some)
    }

    /// Turning a Hand Crank, with anything in hand or nothing, as Create's `HandCrankBlock.use`.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        // A value box takes the click before the block does (`ValueSettingsInputHandler`).
        if let Flow::Cancel = machines::value_box::right_click(host, event) {
            return Flow::Cancel;
        }
        if let Flow::Cancel = depot::right_click(host, event.pos, event.face) {
            return Flow::Cancel;
        }
        if let Flow::Cancel = belt::right_click(host, event.pos) {
            return Flow::Cancel;
        }
        let pos = event.pos;
        if Block::of(&host.block(pos)) != Some(Block::HandCrank) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == SPECTATOR {
            return Flow::Continue;
        }
        // Let the held wrench handle sneak-use before the crank can reverse.
        if player.sneaking
            && [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
                .into_iter()
                .any(|slot| {
                    host.player_equipment(player.uuid, slot)
                        .is_some_and(|stack| &*stack.item == WRENCH)
                })
        {
            return Flow::Continue;
        }
        // Once a click: the off hand's turn would charge the exhaustion again.
        if !util::first_click(host, player.uuid, pos) {
            return Flow::Cancel;
        }
        let backwards = i8::from(player.sneaking);
        host.change_mod_block_entity(pos, &mut |entity| {
            entity.nbt.insert(IN_USE.into(), Tag::Int(CRANK_TICKS));
            if int(&entity.nbt, BACKWARDS) != i32::from(backwards) {
                entity.nbt.insert(BACKWARDS.into(), Tag::Byte(backwards));
            }
        });
        // Turning it is work: Player.causeFoodExhaustion, which creative players skip.
        if player.game_mode != CREATIVE
            && let Some((level, saturation, exhaustion)) = host.player_food(player.uuid)
        {
            if level == 0 {
                machines::advancements::award_player(host, player.uuid, HAND_CRANK);
            }
            let exhaustion = (exhaustion + CRANK_EXHAUSTION).min(40.0);
            host.set_player_status(
                player.uuid,
                None,
                Some((level, saturation, exhaustion)),
                None,
            );
        }
        Flow::Cancel
    }

    /// The wrench picks blocks up while sneaking and adjusts them otherwise.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item == belt::CONNECTOR {
            // `BeltBlock.useItemOn` before the item's own use.
            if let Some(player) = host.acting_player().filter(machines::value_box::can_interact)
                && let Flow::Cancel = machines::belt_slicer::connector(host, &player, event.pos, event.face)
            {
                return Flow::Cancel;
            }
            return belt::use_connector(host, event.pos);
        }
        if &*event.stack.item != WRENCH {
            return Flow::Continue;
        }
        let pos = event.pos;
        let id = host.block(pos);
        let block = Block::of(&id);
        // The Depot can be wrenched too (`DepotBlock implements IWrenchable`), with nothing to turn.
        if block.is_none() && id != depot::ID {
            return Flow::Continue;
        }
        if let Some(player) = host.acting_player()
            && player.sneaking
        {
            // Create's `IWrenchable.onSneakWrenched`: return the drops in survival.
            if matches!(player.game_mode, SURVIVAL | CREATIVE) {
                host.player_break_block(player.uuid, pos, true);
                util::wrench_remove_sound(host, pos);
            }
            return Flow::Cancel;
        }
        let Some(block) = block else {
            return Flow::Continue;
        };
        // `IWrenchable.onWrenched`: turned about the clicked side, unless it couldn't stay that way.
        let key = if matches!(block, Block::Motor | Block::HandCrank | Block::Press) { "facing" } else { "axis" };
        if let Some(clicked) = Dir::from_normal(event.face)
            && let Some(value) = host.block_property(pos, key)
            && let Some(next) = create_kinetics::rules::wrench::turned(key, &value, block == Block::Press, clicked)
            && machines::standing::survives_turned(&*host, pos, &[(key, next)])
        {
            host.set_block_property(pos, key, next);
            util::wrench_rotate_sound(host, pos);
        }
        Flow::Cancel
    }
}

/// The old dispatcher: `Core`, the machine modules and Ponder, behind the old `Hooks`.
static CREATE: LazyLock<Box<dyn Hooks>> = LazyLock::new(create_hooks);

pub(crate) fn create() -> &'static dyn Hooks {
    &**CREATE
}

/// The new API's one `impl Hooks`, which has to be at the crate root. It attaches a Part to every Create block and
/// forwards the global hooks through `compat::events` to the old dispatcher (MIGRATION.md has the table).
#[derive(Default)]
struct Mod;

/// Every `create:` recipe type in `data/create/recipe` (`tools/check_content.py` lists what the data uses).
const CREATE_RECIPE_TYPES: &[&str] = &[
    "create:compacting",
    "create:crushing",
    "create:cutting",
    "create:deploying",
    "create:emptying",
    "create:filling",
    "create:haunting",
    "create:item_application",
    "create:mechanical_crafting",
    "create:milling",
    "create:mixing",
    "create:pressing",
    "create:sandpaper_polishing",
    "create:sequenced_assembly",
    "create:splashing",
];

/// The mod's id up to 0.1.5 (beta1, beta2). It became `create_rs`: the registry keeps `create` for an archived port.
const OLD_ID: &str = "create";

/// Whether a world names the old id as a mod that is no longer loaded.
fn renamed_from_old_id(mismatches: &[mod_api::ModMismatch]) -> bool {
    mismatches.iter().any(|m| m.mod_id == OLD_ID && m.current_version.is_none())
}

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        // The recipe types the data files name: the loader refuses a recipe whose serializer no mod registered.
        for id in CREATE_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        compat::world::register_net(r);
        machines::keys::register(r);
        let _ = r.menu_part(create_kinetics::rules::toolbox_screen::MENU, machines::toolbox_screen::Part);
        let _ = r.menu_part(create_kinetics::rules::blueprint_screen::MENU, machines::blueprint_screen::Part);
        let _ = r.menu_part(create_kinetics::rules::package_port_screen::MENU, machines::package_port_screen::Part);
        for menu in [create_kinetics::rules::schematic_screen::TABLE_MENU, create_kinetics::rules::schematic_screen::CANNON_MENU] {
            let _ = r.menu_part(menu, machines::schematic_screen::Part);
        }
        machines::layered_ore::register(r);
        machines::lava_contact::register(r);
        // Horizon's wasm API has no entity parts. The mod is built natively; `cargo horizon-mod check` compiles it for wasm too.
        #[cfg(not(target_arch = "wasm32"))]
        r.entity_part(create_kinetics::rules::package_entity::ENTITY, machines::package_entity::PackagePart);
        machines::item_copying::register(r);
        // Particle keys are issued at registration only; the glue's `send_particles` needs them later.
        compat::register_particles(r);
        // Item slots and fluid tanks are declared per block entity below (`compat::containers::register_entity`),
        // with the handler that asks `container_accepts`.
        for &id in parts_gen::BLOCKS {
            let full: &'static str = Box::leak(format!("create:{id}").into_boxed_str());
            let key = r.block_key(full);
            r.block_part(key, parts::CreateBlock { id: full });
            compat::containers::register_block(r, full);
        }
        machines::seat::note_blocks(
            create_kinetics::rules::seat::COLOURS
                .iter()
                .map(|colour| r.block_key(&create_kinetics::rules::seat::block_of(colour)))
                .collect(),
        );
        for &id in parts_gen::ITEMS {
            let full: &'static str = Box::leak(format!("create:{id}").into_boxed_str());
            let key = r.item_key(full);
            compat::events::note_item(key, full);
            r.item_part(key, parts::CreateItem { id: full });
        }
        for &id in parts_gen::BLOCK_ENTITIES {
            let full: &'static str = Box::leak(format!("create:{id}").into_boxed_str());
            // Qualified: a bare name would get the mod's id (`create_rs:`), not Create's namespace.
            let kind = r.block_entity_type(full).blocks(&[full]).build();
            r.block_entity_part(&kind, parts::CreateEntity { id: full })
                .expect("a native block entity type");
            compat::containers::register_entity(r, full, &kind);
        }
    }

    fn server_about_to_start(&self, host: &mut dyn mod_api::ServerHost, _: &mut mod_api::ServerAboutToStartEvent) {
        machines::layered_ore::server_about_to_start(&*host);
        machines::toolbox_access::forget();
        machines::package_entity::forget();
    }

    /// Worlds saved with beta1 or beta2 list this mod under its old id, `create`: they are this mod's, and their
    /// `create:` blocks are still registered, so the world opens without asking about a missing mod.
    fn mod_mismatch(&self, _: mod_api::HostSide, event: &mut mod_api::ModMismatchEvent<'_>) {
        if renamed_from_old_id(event.mismatches) {
            event.resolved.push(OLD_ID.to_owned().into());
        }
    }

    fn register_face_sprite_pickers(
        &self,
        _: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterFaceSpritePickersEvent<'_>,
    ) {
        connected_textures::register(event)
    }

    fn modify_baking_result(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::ModifyBakingResultEvent<'_, '_>) {
        connected_textures::keep_faces(event)
    }

    fn register_entity_renderers(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::RegisterEntityRenderersEvent<'_>) {
        machines::potato_projectile::register_entity_renderers(event)
    }

    fn register_entity_render_state_modifiers(
        &self,
        _: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterEntityRenderStateModifiersEvent<'_>,
    ) {
        machines::worn_gear::register_entity_render_state_modifiers(event)
    }

    fn render_arm(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderArmEvent<'_>) -> mod_api::Flow {
        machines::worn_gear::render_arm(host, event)
    }

    fn render_player_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderPlayerPreEvent<'_>) -> mod_api::Flow {
        machines::cardboard_armor::render_player_pre(host, event)
    }

    fn entity_size(&self, host: &dyn mod_api::Host, event: &mut mod_api::EntitySizeEvent<'_>) {
        machines::cardboard_armor::entity_size(host, event);
        machines::package_entity::entity_size(host, event)
    }

    fn living_visibility(&self, host: &dyn mod_api::Host, event: &mut mod_api::LivingVisibilityEvent) {
        machines::cardboard_armor::living_visibility(host, event)
    }

    fn player_item_smithed(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerItemSmithedEvent<'_>) {
        machines::cardboard_armor::player_item_smithed(host, event);
    }

    fn register_special_model_renderer(
        &self,
        _: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterSpecialModelRendererEvent<'_>,
    ) {
        machines::held_tools::register_special_model_renderer(event)
    }

    fn register_select_item_model_property(
        &self,
        _: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterSelectItemModelPropertyEvent<'_>,
    ) {
        event.properties.push(machines::clipboard::TYPE_PROPERTY.into());
    }

    fn item_model_select_property(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::ItemModelSelectPropertyEvent<'_>) {
        machines::clipboard::item_model_select_property(event)
    }

    fn get_arm_pose(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::GetArmPoseEvent<'_>) -> Option<mod_api::ArmPose> {
        machines::held_tools::arm_pose(event)
    }

    fn standalone_models(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::StandaloneModelsEvent<'_>) {
        compat::events::standalone_models(event)
    }

    fn register_particle_providers(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::RegisterParticleProvidersEvent<'_>) {
        machines::fx::register_providers(event)
    }

    fn component_types(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::ComponentTypesEvent<'_>) {
        compat::events::component_types(event)
    }

    fn server_tick(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
        compat::events::server_tick(host, event)
    }

    fn level_tick_pre(&self, host: mod_api::HostSide<'_>, _: &mut mod_api::LevelTickPreEvent) {
        if let mod_api::HostSide::Server(server) = host {
            machines::removed::note_dimension(server.dimension());
        }
    }

    fn level_tick_post(&self, mut host: mod_api::HostSide<'_>, event: &mut mod_api::LevelTickPostEvent) {
        // Create's `ContraptionHandler.tick`: the entities near each moving structure, at the end of the level tick.
        if let mod_api::HostSide::Server(server) = &mut host {
            solid::server::level_tick(&mut **server, event.level);
            machines::copycat_props::level_tick(&mut **server, event.level);
            machines::structure_click::level_tick(&mut **server);
            machines::package_entity::level_tick(&mut **server);
            machines::multi_place::level_tick(&mut **server);
            machines::fx::level_tick(&mut **server);
        }
        compat::events::level_tick_post(host)
    }

    fn block_animate_tick(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::BlockAnimateTickEvent<'_>) {
        machines::crumbs::animate(host, event)
    }

    fn client_tick_post(&self, host: &mut dyn mod_api::ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        machines::cog_placement::client_tick(&*host);
        machines::held_tools::client_tick(&*host);
        machines::potato_projectile::client_tick(&mut *host);
        machines::package_entity::client_tick(&mut *host);
        machines::outliner::client_tick(&*host);
        machines::soul_pulse::client_tick(&*host);
        machines::fx::client_tick(&mut *host);
        machines::crumbs::client_tick(&*host);
        machines::symmetry_wand::client_tick(&mut *host);
        machines::train_overlay::client_tick(&mut *host);
        machines::track_preview::client_tick(&*host);
        machines::soundscape::client_tick(&*host);
        machines::train_sounds::client_tick(&*host);
        machines::minecart_view::client_tick(&*host);
        machines::coupling::client_tick(&*host);
        machines::chain_interaction::client_tick(&mut *host);
        machines::item_look::client_tick(&mut *host);
        machines::worldshaper::client_tick(&*host);
        machines::gauge_connect::client_tick(&mut *host);
        machines::clipboard_values::client_tick(&*host);
        solid::registry::client_tick_over();
        machines::schematic_client::client_tick(&mut *host);
        machines::radial_wrench::client_tick(&mut *host);
        compat::events::client_tick_post(host)
    }

    fn right_click_block(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> mod_api::Flow {
        let turn = util::HandTurn::of(&host, event.click.player, event.click.hand);
        if turn.is_some_and(util::HandTurn::is_late) {
            *event.cancellation_result = mod_api::InteractionResult::Consume;
            return mod_api::Flow::Cancel;
        }
        let flow = hand_clicks_block(host, event);
        if let (Some(turn), mod_api::Flow::Cancel) = (turn, flow) {
            turn.took();
        }
        flow
    }

    fn right_click_item(&self, mut host: mod_api::HostSide<'_>, event: &mut mod_api::RightClickItemEvent<'_>) -> mod_api::Flow {
        machines::structure_click::right_click_item(&mut host, event)
    }

    fn right_click_empty(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::RightClickEmptyEvent) {
        machines::structure_click::right_click_empty(host, event)
    }

    fn mouse_scrolling(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::MouseScrollingEvent) -> mod_api::Flow {
        // Create's order (`InputEvents.onMouseScrolled`): a driver's throttle first.
        if machines::train_controls::scroll(event.scroll[1]) {
            return mod_api::Flow::Cancel;
        }
        if let mod_api::Flow::Cancel = machines::schematic_client::mouse_scrolling(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        machines::structure_click::mouse_scrolling(host, event)
    }

    fn left_click_block(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> mod_api::Flow {
        compat::events::left_click_block(host, event)
    }

    fn model_baking_completed(&self, host: &mut dyn mod_api::ClientHost, _: &mut mod_api::ModelBakingCompletedEvent) {
        compat::events::model_baking_completed(host)
    }

    fn block_step_on(&self, event: &mut mod_api::BlockStepOnEvent<'_>) {
        machines::seat::step_on(event);
        compat::events::block_step_on(event)
    }

    fn render_gui_post(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderGuiPostEvent<'_>) {
        machines::cog_placement::render_gui_post(host, event);
        compat::client::render_gui_post(host, event)
    }

    fn gui_layer_post(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerPostEvent<'_>) {
        machines::train_controls::gui_layer_post(host, event);
        machines::track_preview::gui_layer_post(host, event)
    }

    fn gui_layer_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerPreEvent<'_>) -> mod_api::Flow {
        machines::cardboard_armor::gui_layer_pre(host, event);
        if machines::track_preview::hides_layer(event.layer) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn submit_custom_geometry(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        machines::cog_placement::submit_custom_geometry(host, event);
        machines::train_overlay::submit_custom_geometry(host, event)
    }

    fn entity_join_level(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityJoinLevelEvent<'_>) -> mod_api::Flow {
        machines::minecart_contraption::entity_join_level(host, event);
        machines::seat::entity_join_level(event);
        machines::package_entity::entity_join_level(&*host, event);
        if machines::potato_projectile::is_stale(event) {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }

    fn entity_leave_level(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityLeaveLevelEvent<'_>) {
        machines::package_entity::entity_leave_level(event);
        machines::coupling::entity_leave_level(host, event)
    }

    fn render_non_living_post(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderNonLivingPostEvent<'_>) {
        machines::coupling::render_non_living_post(host, event)
    }

    fn render_living_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLivingPreEvent<'_>) -> mod_api::Flow {
        if machines::package_entity::render_living_pre(host, event) {
            return mod_api::Flow::Cancel;
        }
        machines::minecart_view::render_living_pre(host, event)
    }

    fn item_tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        machines::item_description::item_tooltip(host, event);
        machines::blueprint_screen::item_tooltip(host, event)
    }

    fn render_tooltip_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::RenderTooltipPreEvent<'_>,
    ) -> mod_api::Flow {
        compat::client::render_tooltip_pre(host, event)
    }

    fn input_key(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::InputKeyEvent<'_>) {
        compat::client::input_key(host, event)
    }

    fn mouse_button_post(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::MouseButtonPostEvent) {
        compat::client::mouse_button_post(host, event)
    }

    fn movement_input(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MovementInputEvent) {
        compat::client::movement_input(host, event)
    }

    fn extract_block_screen_effect(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ExtractBlockScreenEffectEvent,
    ) -> mod_api::Flow {
        machines::diving::screen_effect(host, event)
    }

    fn render_fog(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderFogEvent<'_>) {
        machines::diving::render_fog(host, event)
    }

    fn screen_render_post(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        compat::client::screen_render_post(host, event)
    }

    fn screen_render_foreground(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderForegroundEvent<'_>) {
        machines::toolbox_screen::foreground(host, event);
        machines::package_port_screen::foreground(host, event);
        machines::schematic_screen::foreground(host, event);
        machines::blueprint_screen::foreground(host, event)
    }

    fn screen_closing(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenClosingEvent<'_>) {
        compat::client::screen_closing(host, event)
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        compat::client::screen_key_pressed_pre(host, event)
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> mod_api::Flow {
        compat::client::screen_char_typed_pre(host, event)
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        compat::client::screen_mouse_button_pressed_pre(host, event)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> mod_api::Flow {
        compat::client::screen_mouse_button_released_pre(host, event)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> mod_api::Flow {
        compat::client::screen_mouse_scrolled_pre(host, event)
    }

    fn break_block(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> mod_api::Flow {
        compat::world::break_block(host, event)
    }

    fn entity_place(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityPlaceEvent) -> mod_api::Flow {
        // The glue in the off hand may refuse the block, so it is asked first.
        if matches!(machines::super_glue::placed(host, event), mod_api::Flow::Cancel) {
            return mod_api::Flow::Cancel;
        }
        let flow = compat::world::entity_place(host, event);
        if matches!(flow, mod_api::Flow::Continue) {
            machines::extendo_grip::placed(host, event);
        }
        flow
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> mod_api::Flow {
        if let mod_api::Flow::Cancel = machines::schematic_client::interaction_key(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        if let mod_api::Flow::Cancel = machines::train_overlay::interaction_key(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        if let mod_api::Flow::Cancel = machines::structure_click::interaction_key(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        if let mod_api::Flow::Cancel = machines::gauge_connect::interaction_key(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        if let mod_api::Flow::Cancel = machines::clipboard_values::interaction_key(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        if let mod_api::Flow::Cancel = machines::table_cloth::interaction_key(&mut *host, event) {
            return mod_api::Flow::Cancel;
        }
        machines::linked_controller::interaction_key(&mut *host, event);
        machines::chain_interaction::interaction_key(host, event)
    }

    fn block_highlight(&self, host: &dyn mod_api::ClientHost, _: &mut mod_api::BlockHighlightEvent) -> mod_api::Flow {
        if machines::chain_interaction::hides_block_outline() || machines::table_cloth::hides_block_outline(host) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn set_player_pose(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::SetPlayerPoseEvent<'_>) {
        machines::chain_interaction::set_player_pose(host, event)
    }

    fn entity_interact(
        &self,
        mut host: mod_api::HostSide<'_>,
        event: &mut mod_api::EntityInteractEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        if let Some(result) = machines::package_entity::entity_interact(&mut host, event) {
            return Some(result);
        }
        compat::world::entity_interact(host, event)
    }

    fn player_tick_pre(&self, mut host: mod_api::HostSide<'_>, event: &mut mod_api::PlayerTickPreEvent) {
        if let mod_api::HostSide::Client(client) = &mut host {
            solid::client::player_tick_pre(&mut **client, event.player);
            machines::crushing_wheel::player_tick_pre(&mut **client, event.player);
        }
        compat::world::player_tick_pre(host, event)
    }

    fn player_tick_post(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::PlayerTickPostEvent) {
        // Create's `ContraptionHandler.tick` for the client's own player, after its move and its report of it.
        if let mod_api::HostSide::Client(client) = host {
            // Belts after the structures, whose pass wants to know how the player's own move ended.
            let on_ground = event.player.collision_flags(&*client).is_some_and(|flags| flags.below);
            solid::client::player_tick_post(client, event.player);
            machines::belt_carry::client_tick(client, event.player, on_ground);
        }
    }

    fn living_fall(&self, _: &dyn mod_api::LoopContext, event: &mut mod_api::LivingFallEvent<'_>) -> mod_api::Flow {
        solid::client::living_fall(event);
        if machines::package_entity::living_fall(event) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn mob_effect_applicable(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::MobEffectApplicableEvent,
    ) -> Option<mod_api::EffectApplicable> {
        machines::package_entity::mob_effect_applicable(&*host, event)
    }

    fn living_change_target(&self, host: &dyn mod_api::Host, event: &mut mod_api::LivingChangeTargetEvent<'_>) -> mod_api::Flow {
        if machines::package_entity::living_change_target(host, event) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn client_pick(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::ClientPickEvent<'_>) -> mod_api::Flow {
        if machines::package_entity::client_pick(host, event) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn serverbound_packet_body(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::ServerboundPacketBodyEvent<'_>,
    ) -> mod_api::Flow {
        solid::server::movement_report(&*host, event);
        mod_api::Flow::Continue
    }

    fn entity_tick_listened(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityTickListenedEvent) {
        compat::world::entity_tick_listened(host, event)
    }

    fn entity_tick_post(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityTickPostEvent<'_>) {
        compat::world::entity_tick_post(host, event)
    }

    fn living_breathe(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LivingBreatheEvent) {
        compat::world::living_breathe(host, event)
    }

    fn living_incoming_damage(
        &self,
        _: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingIncomingDamageEvent<'_>,
    ) -> mod_api::Flow {
        if machines::package_entity::living_incoming_damage(event) {
            return mod_api::Flow::Cancel;
        }
        compat::world::living_incoming_damage(event)
    }

    fn living_drops(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LivingDropsEvent<'_>) -> mod_api::Flow {
        machines::deployer_use::living_drops(host, event);
        mod_api::Flow::Continue
    }

    fn living_experience_drop(
        &self,
        _: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::LivingExperienceDropEvent<'_>,
    ) -> mod_api::Flow {
        machines::deployer_use::living_experience_drop(event)
    }

    fn living_knockback(
        &self,
        _: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingKnockbackEvent<'_>,
    ) -> mod_api::Flow {
        compat::world::living_knockback(event)
    }

    /// A bell at `pos` is about to ring: a Create bell's ring is taken over (`machines/bell.rs`).
    fn bell_ring(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BellRingEvent) -> mod_api::Flow {
        machines::bell::bell_ring(level, event)
    }

    fn hears_projectile_impacts(&self, host: &dyn mod_api::Host, event: &mut mod_api::HearsProjectileImpactsEvent) {
        compat::world::hears_projectile_impacts(host, event)
    }

    fn projectile_impact(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::ProjectileImpactEvent<'_>,
    ) -> mod_api::Flow {
        compat::world::projectile_impact(host, event)
    }

    fn loot_drops(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LootDropsEvent<'_>) {
        compat::world::loot_drops(host, event)
    }

    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> mod_api::Flow {
        machines::removed::block_drops(level, event);
        mod_api::Flow::Continue
    }

    fn menu_clicked(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuClickedEvent) {
        compat::world::menu_clicked(host, event)
    }

    fn menu_closed(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuClosedEvent) {
        compat::world::menu_closed(host, event)
    }

    fn register_commands(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        compat::world::register_commands(host, event)
    }

    fn run_mod_command(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::RunModCommandEvent<'_>,
    ) -> mod_api::Flow {
        compat::world::run_mod_command(host, event)
    }

    fn client_setup(&self, host: &mut dyn mod_api::ClientHost, _: &mut mod_api::ClientSetupEvent) {
        machines::train_hat::client_setup(host)
    }

    fn register_entity_layers(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::RegisterEntityLayersEvent<'_>) {
        machines::train_hat::register_entity_layers(event);
        machines::worn_gear::register_entity_layers(event)
    }

    fn render_level_stage(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLevelStageEvent<'_>) {

        compat::client::render_level_stage(host, event)
    }

    fn living_entity_use_item_start(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::LivingEntityUseItemStartEvent<'_>,
    ) -> mod_api::Flow {
        sand_paper_hand::use_start(&host, event);
        mod_api::Flow::Continue
    }

    fn living_entity_use_item_tick(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::LivingEntityUseItemTickEvent<'_>,
    ) -> mod_api::Flow {
        sand_paper_hand::use_tick(&host, event);
        compat::items::living_entity_use_item_tick(host, event)
    }

    fn living_entity_use_item_stop(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::LivingEntityUseItemStopEvent<'_>,
    ) -> mod_api::Flow {
        sand_paper_hand::use_over(&host, event.entity);
        mod_api::Flow::Continue
    }

    fn living_entity_use_item_finish(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::LivingEntityUseItemFinishEvent<'_>,
    ) {
        sand_paper_hand::use_over(&host, event.entity);
        compat::items::living_entity_use_item_finish(host, event)
    }

    fn render_hand(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderHandEvent<'_, '_>) -> mod_api::Flow {
        match sand_paper_hand::render_hand(host, event) {
            mod_api::Flow::Continue => machines::held_tools::render_hand(host, event),
            cancelled => cancelled,
        }
    }
}

#[cfg(test)]
mod old_id {
    use super::*;

    fn mismatch(id: &str, current: Option<&str>) -> mod_api::ModMismatch {
        mod_api::ModMismatch {
            mod_id: id.into(),
            saved_version: "0.1.5".into(),
            current_version: current.map(Into::into),
        }
    }

    #[test]
    fn a_world_saved_with_the_old_id_is_this_mods() {
        assert!(renamed_from_old_id(&[mismatch("other", None), mismatch("create", None)]));
    }

    #[test]
    fn other_mods_and_a_loaded_create_are_left_alone() {
        assert!(!renamed_from_old_id(&[mismatch("other", None)]));
        assert!(!renamed_from_old_id(&[mismatch("create", Some("1.0.0"))]));
        assert!(!renamed_from_old_id(&[]));
    }
}

/// One hand's turn of a click on a block, on both sides (`right_click_block`).
fn hand_clicks_block(mut host: mod_api::HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> mod_api::Flow {
    machines::track_preview::right_click_block(&mut host, event);
    if let mod_api::Flow::Cancel = machines::cog_placement::right_click_block(&mut host, event) {
        return mod_api::Flow::Cancel;
    }
    if let mod_api::Flow::Cancel = machines::placement_helpers::right_click_block(&mut host, event) {
        return mod_api::Flow::Cancel;
    }
    if let mod_api::Flow::Cancel = machines::palettes::right_click_block(&mut host, event) {
        return mod_api::Flow::Cancel;
    }
    if let mod_api::Flow::Cancel = machines::structure_click::right_click_block(&mut host, event) {
        return mod_api::Flow::Cancel;
    }
    if let mod_api::Flow::Cancel = machines::click_client::right_click_block(&host, event) {
        return mod_api::Flow::Cancel;
    }
    let flow = match machines::click_client::skips_block(&mut host, event) {
        Some(flow) => flow,
        None => compat::events::right_click_block(host, event),
    };
    if let mod_api::Flow::Cancel = flow
        && matches!(*event.cancellation_result, mod_api::InteractionResult::Pass)
    {
        // A cancel that answers PASS goes on to the held item's own use (Horizon: "its PASS goes on to Item.use"):
        // a lava bucket clicked on a value box's filter slot placed its lava. Create's modules took the click, so
        // it is consumed.
        *event.cancellation_result = mod_api::InteractionResult::Consume;
    }
    flow
}

#[cfg(test)]
mod dump_block_entities {
    use super::*;

    struct NoHost;
    impl compat::Host for NoHost {}

    /// Asks every module, for every block the content declares, whether it has a block entity, and writes the
    /// names to `$CREATE_BLOCK_ENTITIES_OUT` (tools/block_entities.txt, via tools/dump_block_entities.sh).
    #[test]
    #[ignore = "writes tools/block_entities.txt; run by tools/dump_block_entities.sh"]
    fn dump_block_entities() {
        let mut names = Vec::new();
        for &id in parts_gen::BLOCKS {
            let full = format!("create:{id}");
            let mut event = compat::BlockEntityEvent { block: &full };
            if create().block_entity(&mut NoHost, &mut event).is_some() {
                names.push(id);
            }
        }
        let text = names.join("
") + "
";
        match std::env::var("CREATE_BLOCK_ENTITIES_OUT") {
            Ok(path) => std::fs::write(path, text).expect("writing the list"),
            Err(_) => print!("{text}"),
        }
    }
}
