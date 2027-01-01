//! Create's tools in the hand, in a slot and in other players' hands (`CustomRenderedItemModelRenderer` and its five
//! renderers, `ExtendoGripRenderHandler`, `ShootableGadgetRenderHandler`, `PotatoCannonRenderHandler`, `ZapperRenderHandler`):
//! the parts that turn, reach out and glow, the arm that holds the gadgets, their recoil and the Worldshaper's beam. What is
//! drawn where is `create_kinetics::rules::held_item`; this is the glue:
//!
//! - an item's definition (`items/*.json`) names the special model `create:held_tool`, which [`HeldTool`] answers each frame;
//! - `render_hand` draws the first-person hand itself, as Create's handlers do, so the parts can move and glow;
//! - `get_arm_pose`: a gadget is held in both hands (`CustomArmPoseItem`), but for a swing;
//! - `item_decorations`: the Potato Cannon's next shot in the corner of its icon, and the Worldshaper's block;
//! - the server tells the clients about a shot on `create:gadget_shot`.
//!
//! Known differences from Create, for the README (more in the rules' header):
//! - A player's hidden sleeve still shows on the arm that holds a gadget.
//! - The Potato Cannon's muzzle shows no item crumbs and no air puffs.

use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use create_kinetics::rules::held_item::{self as rules, ControllerMotion, GripSwing, InHand, Light, Recoil, Tool};
use create_kinetics::rules::sandpaper_hand::Op;
use create_kinetics::rules::potato_cannon;
use crate::compat::adapter::{self, Adapter};
use crate::compat::{events, BlockEntityDraw, Hooks, Host, NetFromServerEvent, StandaloneModelsEvent, WorldPrimitivesEvent};

use super::linked_controller;
use crate::util;

const CHANNEL: &str = "create:gadget_shot";
/// The special model type the tools' item definitions name.
const SPECIAL: &str = "create:held_tool";
/// Players this near see a beam.
const SEEN_FROM: f64 = 128.0;

struct Tools;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Tools)
}

struct Beam {
    from: [f64; 3],
    to: [f64; 3],
    ticks: u32,
}

/// What the client's tick moves on.
struct Motion {
    /// The player's main hand is the left one (`Options.mainHand`).
    main_left: bool,
    grip: GripSwing,
    cannon: Recoil,
    shaper: Recoil,
    controller: ControllerMotion,
    beams: Vec<Beam>,
}

static MOTION: Mutex<Motion> = Mutex::new(Motion {
    main_left: false,
    grip: GripSwing::REST,
    cannon: Recoil::REST,
    shaper: Recoil::REST,
    controller: ControllerMotion::REST,
    beams: Vec::new(),
});

fn motion() -> MutexGuard<'static, Motion> {
    MOTION.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tool_of(stack: &mod_api::ItemStack) -> Option<Tool> {
    events::item_id(stack.item()).and_then(Tool::of)
}

// --- every view but the first-person hand ---------------------------------------------------------------------------------

struct HeldTool;

impl mod_api::SpecialModelRenderer for HeldTool {
    fn extract(
        &self,
        _: &dyn mod_api::ClientHost,
        stack: &mod_api::ItemStack,
        _: &mod_api::Tag,
    ) -> Result<Vec<mod_api::SpecialModelPart>, String> {
        static START: LazyLock<Instant> = LazyLock::new(Instant::now);
        let tool = tool_of(stack).ok_or("not one of Create's held tools")?;
        // An hour in ticks: the turns start over long before a float loses a frame.
        let time = (START.elapsed().as_secs_f64() * 20.0) % 72_000.0;
        Ok(rules::parts(tool, time as f32, None)
            .into_iter()
            .map(|part| mod_api::SpecialModelPart::new(part.model).with_transform(rules::matrix(&part.ops)))
            .collect())
    }
}

pub(crate) fn register_special_model_renderer(event: &mut mod_api::RegisterSpecialModelRendererEvent<'_>) {
    event.renderers.register_with_context(SPECIAL.into(), mod_api::SpecialModelContext::FRAME, Arc::new(HeldTool));
}

/// `CustomArmPoseItem.getArmPose` of the two gadgets.
pub(crate) fn arm_pose(event: &mod_api::GetArmPoseEvent<'_>) -> Option<mod_api::ArmPose> {
    (tool_of(event.stack).is_some_and(Tool::shoots) && !event.humanoid.is_swinging).then_some(mod_api::ArmPose::CrossbowHold)
}

/// `PotatoCannonItemRenderer.DECORATOR` and `ZapperItemRenderer.renderBlockUsed`.
pub(crate) fn decorations(host: &dyn mod_api::ClientHost, event: &mut mod_api::ItemDecorationsEvent<'_>) {
    let (item, at, size) = match tool_of(event.stack) {
        Some(Tool::PotatoCannon) => {
            let Some(ammo) = next_shot(host) else { return };
            (ammo, [event.x, event.y + 8.0], 8.0)
        }
        Some(Tool::Worldshaper) => {
            let Some(block) = events::stack_old(host, event.stack).and_then(|stack| super::worldshaper::block_used(&stack)) else {
                return;
            };
            (block, [event.x, event.y + 11.0], 5.0)
        }
        _ => return,
    };
    let Ok(id) = mod_api::Identifier::parse(&item) else { return };
    if let Some(key) = host.item_key(&id) {
        event.draw.item(key, at, size);
    }
}

/// `PotatoCannonItem.getAmmo` for the window's player.
fn next_shot(host: &dyn mod_api::ClientHost) -> Option<String> {
    let uuid = host.local_player()?.uuid();
    let host = Adapter::Client(host);
    let mut ids = vec![host.player_equipment(uuid, crate::compat::EquipmentSlot::OffHand).map(|stack| stack.item.to_string())];
    ids.extend(host.player_stacks(uuid)?.into_iter().map(|stack| stack.map(|stack| stack.item.to_string())));
    let slots: Vec<Option<&str>> = ids.iter().map(Option::as_deref).collect();
    let (slot, _) = potato_cannon::find_ammo(&slots)?;
    ids.swap_remove(slot)
}

/// `ItemStack.hasFoil`.
fn foil(stack: &mod_api::ItemStack) -> bool {
    !stack.enchantments().is_empty()
}

// --- the first-person hand ------------------------------------------------------------------------------------------------

pub(super) fn apply(draw: &mut dyn mod_api::BlockEntityDrawContext, ops: &[Op]) {
    for op in ops {
        match *op {
            Op::Translate(by) => draw.translate(by),
            Op::Rotate(axis, degrees) => draw.rotate_about(axis, degrees, [0.0; 3]),
            Op::Scale(by) => draw.scale(by),
        }
    }
}

/// `tool` where the pose stands: its display's place is part of the pose already.
fn draw_parts(draw: &mut dyn mod_api::BlockEntityDrawContext, tool: Tool, hand: &InHand, foil: bool) {
    // The clock starts over each hour, before a float gets coarse.
    let time = (draw.animation_time() % 72_000.0) as f32;
    let own = draw.light();
    let packed = |block: u8, sky: u8| u32::from(sky) * 16 | (u32::from(block) * 16) << 8;
    if foil {
        draw.set_glint(true);
    }
    for part in rules::parts(tool, time, Some(hand)) {
        let Some(model) = adapter::model(part.model) else { continue };
        draw.push();
        apply(draw, &part.ops);
        draw.translate([-0.5; 3]);
        match part.light {
            Light::World => {}
            Light::Glow { block, sky } => {
                draw.set_shade(false);
                draw.set_light(packed(block, sky));
            }
            Light::Level { block, sky } => draw.set_light(packed(block, sky)),
        }
        let _ = draw.model(model, 0xFFFF_FFFF);
        if part.light != Light::World {
            draw.set_shade(true);
            draw.set_light(own);
        }
        draw.pop();
    }
    if foil {
        draw.set_glint(false);
    }
}

/// `PlayerRenderer.renderRightHand` and `renderLeftHand`: the player's bare arm.
fn draw_arm(host: &dyn mod_api::ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, left: bool) {
    /// The two arms of the wide and of the slim model: right, left.
    static ARMS: OnceLock<[Option<[mod_api::ModelPart; 2]>; 2]> = OnceLock::new();
    let arms = ARMS.get_or_init(|| {
        ["minecraft:player#main", "minecraft:player_slim#main"].map(|layer| {
            let model = host.bake_layer(layer)?;
            let arm = |name: &str, z_rot: f32| {
                let mut arm = model.get_child(name)?.clone();
                arm.reset_pose();
                arm.z_rot = z_rot;
                Some(arm)
            };
            Some([arm("right_arm", 0.1)?, arm("left_arm", -0.1)?])
        })
    });
    let Some((sprite, slim)) = host.local_player_arm_skin() else { return };
    if let Some(arms) = &arms[usize::from(slim)] {
        draw.model_part(&arms[usize::from(left)], sprite, 0xFF_FFFF);
    }
}

fn held(host: &dyn mod_api::ClientHost, player: u128, slot: mod_api::EquipmentSlot) -> Option<mod_api::ItemStack> {
    host.living(host.player(player)?.entity())?.equipment(host, slot).filter(|stack| stack.count() > 0)
}

/// `render_hand`: draws the hands that hold one of the tools; every other hand is the game's.
pub(crate) fn render_hand(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderHandEvent<'_, '_>) -> mod_api::Flow {
    let render = &*event.render;
    let main = render.hand == mod_api::Hand::Main;
    let left = host.gui_options().main_hand_left == main;
    let (equip, swing, partial) = (render.equip, render.swing, render.partial);
    let tool = render.stack.and_then(tool_of);

    // An Extendo Grip in either hand takes over the main hand's drawing (`ExtendoGripRenderHandler`).
    let off_grip = if main {
        held(host, render.player, mod_api::EquipmentSlot::OffHand).filter(|stack| tool_of(stack) == Some(Tool::ExtendoGrip))
    } else {
        None
    };
    if !main && tool == Some(Tool::ExtendoGrip) {
        return mod_api::Flow::Cancel;
    }
    if off_grip.is_some() || tool == Some(Tool::ExtendoGrip) {
        let block = render.stack.filter(|_| off_grip.is_some()).and_then(|stack| block_item(host, stack));
        let animation = {
            let mut motion = motion();
            motion.grip.swung(swing);
            motion.grip.at(partial)
        };
        let equip = rules::grip_equip(equip, block.is_some());
        let hand = InHand { animation, holds_block: block == Some(true), ..InHand::default() };
        let shines = off_grip.as_ref().or(render.stack).is_some_and(foil);
        let carried = render.stack.filter(|_| off_grip.is_some());
        let draw = &mut *event.draw;
        draw.push();
        apply(draw, &rules::grip_arm(left, equip));
        draw_arm(host, draw, left);
        draw.pop();
        draw.push();
        apply(draw, &rules::grip_tool(left, equip));
        apply(draw, &rules::display(Tool::ExtendoGrip, left));
        draw_parts(draw, Tool::ExtendoGrip, &hand, shines);
        if let Some(stack) = carried {
            apply(draw, &rules::grip_held(left, animation, block == Some(true)));
            let display =
                if left { mod_api::ItemDisplayContext::FirstPersonLeftHand } else { mod_api::ItemDisplayContext::FirstPersonRightHand };
            draw.item(stack, display, None, 0);
        }
        draw.pop();
        return mod_api::Flow::Cancel;
    }

    let (Some(tool), Some(stack)) = (tool, render.stack) else { return mod_api::Flow::Continue };
    let shines = foil(stack);
    let draw = &mut *event.draw;
    if tool.shoots() {
        let (recoil, equip) = {
            let motion = motion();
            let gadget = if tool == Tool::PotatoCannon { &motion.cannon } else { &motion.shaper };
            (gadget.at(left, partial), gadget.equip(left, equip))
        };
        draw.push();
        apply(draw, &rules::gadget_arm(tool, left, equip, swing, recoil));
        draw_arm(host, draw, left);
        draw.pop();
        draw.push();
        apply(draw, &rules::gadget_tool(tool, left, equip, swing, recoil));
        apply(draw, &rules::display(tool, left));
        draw_parts(draw, tool, &InHand { animation: recoil, ..InHand::default() }, shines);
        draw.pop();
        return mod_api::Flow::Cancel;
    }

    let mut hand = InHand::default();
    draw.push();
    apply(draw, &rules::arm(left, equip, swing));
    apply(draw, &rules::display(tool, left));
    // The main hand's controller is the one in use, or the other's without one there.
    let used = main || held(host, event.render.player, mod_api::EquipmentSlot::MainHand).as_ref().and_then(tool_of) != Some(tool);
    if tool == Tool::LinkedController && used {
        let motion = motion();
        apply(draw, &rules::controller_raised(left, motion.controller.raised(partial)));
        let (active, binding) = linked_controller::in_use();
        hand.controller = rules::Controller { active, binding, pressed: motion.controller.pressed(partial) };
    }
    draw_parts(draw, tool, &hand, shines);
    draw.pop();
    mod_api::Flow::Cancel
}

/// `LinkedControllerItemRenderer.renderInLectern`: the controller on a lectern someone uses is powered, and its buttons go in
/// for the player using it.
pub(super) fn draw_on_lectern(draw: &mut BlockEntityDraw, used: bool, mine: bool) {
    let pressed = if mine { motion().controller.pressed(draw.partial) } else { [0.0; 6] };
    let controller = rules::Controller { active: used, binding: false, pressed };
    draw_parts(draw.ctx(), Tool::LinkedController, &InHand { controller, ..InHand::default() }, false);
}

/// `None` for an item that is no block, else whether its item is a 3D block (`isGui3d`).
fn block_item(host: &dyn mod_api::ClientHost, stack: &mod_api::ItemStack) -> Option<bool> {
    let old = events::stack_old(host, stack)?;
    host.block_state_id(&old.item)?;
    Some(!rules::flat_block_item(&old.item))
}

// --- the shots ------------------------------------------------------------------------------------------------------------

/// `ShootableGadgetItemMethods.sendPackets`: the shooter's hand kicks, and everyone near sees the beam. `barrel` is
/// `getGunBarrelVec`.
pub(super) fn shot(host: &mut dyn Host, shooter: u128, tool: Tool, off_hand: bool, barrel: [f64; 3], target: Option<[f64; 3]>) {
    let mut data = vec![u8::from(tool == Tool::Worldshaper), u8::from(off_hand), 0];
    for c in barrel.into_iter().chain(target.into_iter().flatten()) {
        data.extend_from_slice(&c.to_le_bytes());
    }
    let dimension = host.dimension();
    for player in host.server_players() {
        if player.uuid == shooter {
            data[2] = 1;
        } else if target.is_some()
            && player.dimension == dimension
            && (0..3).map(|i| (player.position[i] - barrel[i]).powi(2)).sum::<f64>() < SEEN_FROM * SEEN_FROM
        {
            data[2] = 0;
        } else {
            continue;
        }
        let _ = host.net_send_to_player(player.uuid, CHANNEL, &data);
    }
}

pub(crate) fn client_tick(host: &dyn mod_api::ClientHost) {
    // Goes on behind an open screen, as Create's handlers do.
    if !util::in_world(host) {
        return;
    }
    let (active, _) = linked_controller::in_use();
    let mut motion = motion();
    motion.main_left = host.gui_options().main_hand_left;
    motion.grip.tick();
    motion.cannon.tick();
    motion.shaper.tick();
    motion.controller.tick(active, linked_controller::is_down);
    motion.beams.retain_mut(|beam| {
        beam.ticks += 1;
        rules::beam(beam.ticks).is_some()
    });
}

impl Hooks for Tools {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for model in rules::MODELS {
            if !event.models.iter().any(|known| known == model) {
                event.models.push(model.to_owned());
            }
        }
    }

    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != CHANNEL || !host.window() {
            return;
        }
        let Some((&[shaper, off_hand, mine], points)) = event.data.split_first_chunk::<3>().map(|(a, b)| (a, b)) else { return };
        let numbers: Vec<f64> = points.as_chunks::<8>().0.iter().map(|bytes| f64::from_le_bytes(*bytes)).collect();
        let mut motion = motion();
        if mine == 1 {
            let left = motion.main_left != (off_hand == 1);
            if shaper == 1 { &mut motion.shaper } else { &mut motion.cannon }.shoot(left);
        }
        if let [a, b, c, x, y, z] = numbers[..] {
            motion.beams.push(Beam { from: [a, b, c], to: [x, y, z], ticks: 0 });
        }
    }

    /// `ZapperRenderHandler.tick`: a white line from the barrel to where the shot went, thinner every tick.
    fn world_primitives(&self, _: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        for beam in &motion().beams {
            let Some(bright) = rules::beam(beam.ticks) else { continue };
            for side in rules::beam_sides(beam.from, beam.to, f64::from(bright) / 8.0).into_iter().flatten() {
                event.primitives.quad(side, 0xFFFF_FFFF);
            }
        }
    }
}
