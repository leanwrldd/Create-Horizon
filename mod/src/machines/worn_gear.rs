//! What worn gear adds to its wearer's model: the backtank on the back with its turning cogs (`BacktankArmorLayer`), and the
//! netherite backtank's sleeve on the first-person arm (`NetheriteBacktankFirstPersonRenderer`). The armour itself is
//! Horizon's own drawing of Create's sheets, named by the equipment assets in `tools/content/`.
//!
//! Known difference from Create, for the README: an armour stand shows a backtank's straps without the tank (Horizon gives
//! armour stands no layers).

use std::sync::Arc;

use create_kinetics::rules::backtank as tank;
use mod_api::{
    BlockEntityDrawContext, CubeDeformation, CubeListBuilder, EntityRef, EntityRenderState, EntityRenderStateValues, HumanoidPart,
    LayerDefinition, MeshDefinition, ModelPart, PartPose, PosedParts, Tag,
};

use crate::compat::{EquipmentSlot, Hooks};

/// The value a wearer's render state carries: which tank, with [`GLINT`] for an enchanted one.
const WORN: &str = "create:backtank";
const COPPER: i32 = 1;
const NETHERITE: i32 = 2;
const GLINT: i32 = 4;

/// The sheet of the sleeve, as `tools/content/backtank.py` names it for the atlas.
const SLEEVE: &str = "create:entity/netherite_diving_arm";

/// Vanilla's humanoid models that wear armour (`LivingEntityRenderer`s with a `HumanoidModel`).
const HUMANOIDS: [&str; 13] = [
    "minecraft:zombie",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:zombie_villager",
    "minecraft:zombified_piglin",
    "minecraft:piglin",
    "minecraft:piglin_brute",
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:wither_skeleton",
    "minecraft:bogged",
    "minecraft:parched",
    "minecraft:giant",
];

struct Gear;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Gear)
}

impl Hooks for Gear {}

fn worn(host: &dyn mod_api::Host, entity: EntityRef) -> Option<i32> {
    let stack = host.living(entity)?.equipment(host, EquipmentSlot::Chest)?;
    let which = match stack.item().id(host).as_str() {
        tank::COPPER => COPPER,
        tank::NETHERITE => NETHERITE,
        _ => return None,
    };
    Some(which | if stack.enchantments().is_empty() { 0 } else { GLINT })
}

/// Reads the wearer's tank for the layer, which has no host.
struct Reads;

impl mod_api::EntityRenderStateModifier for Reads {
    fn modify(&self, host: &dyn mod_api::ClientHost, entity: EntityRef, values: &mut EntityRenderStateValues) -> Result<(), String> {
        if let Some(worn) = worn(host, entity) {
            values.set(WORN, Tag::Int(worn));
        }
        Ok(())
    }
}

/// `BacktankArmorLayer`.
struct Tank;

impl mod_api::EntityRenderLayer for Tank {
    fn submit(&self, entity: &EntityRenderState, parts: Option<&PosedParts>, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(Tag::Int(worn)) = entity.values.get(WORN) else { return Ok(()) };
        let Some(body) = parts.and_then(|parts| parts.get(HumanoidPart::Body)).map(|part| part.pose) else { return Ok(()) };
        if entity.living.as_ref().is_some_and(|living| living.pose == mod_api::Pose::Sleeping) || !draw.model_frame() {
            return Ok(());
        }
        let name = if worn & NETHERITE != 0 { "netherite_backtank" } else { "copper_backtank" };
        let part = |part: &str| crate::compat::adapter::model(&format!("create:block/{name}/{part}"));
        draw.push();
        // `ModelPart.translateAndRotate`.
        draw.translate([body.x / 16.0, body.y / 16.0, body.z / 16.0]);
        draw.rotate_about([0.0, 0.0, 1.0], body.z_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], body.y_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], body.x_rot.to_degrees(), [0.0; 3]);
        draw.scale([body.x_scale, body.y_scale, body.z_scale]);
        draw.translate([-0.5, 10.0 / 16.0, 1.0]);
        draw.scale([1.0, -1.0, -1.0]);
        draw.set_shade(false);
        draw.set_glint(worn & GLINT != 0);
        // `block`: the body is Create's model for `facing=south`, turned half round from north.
        if let Some(model) = part("block") {
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.5; 3]);
            let _ = draw.model(model, u32::MAX);
            draw.pop();
        }
        if let Some(model) = part("block_shaft_input") {
            draw.push();
            draw.translate([0.0, -3.0 / 16.0, 0.0]);
            let _ = draw.model(model, u32::MAX);
            draw.pop();
        }
        if let Some(model) = part("block_cogs") {
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.5; 3]);
            let turned = (2.0 * draw.animation_time()).rem_euclid(360.0) as f32;
            draw.rotate_about([1.0, 0.0, 0.0], turned, [0.0, 6.5 / 16.0, 11.0 / 16.0]);
            let _ = draw.model(model, u32::MAX);
            draw.pop();
        }
        draw.set_glint(false);
        draw.set_shade(true);
        draw.pop();
        Ok(())
    }
}

/// `PlayerModel`'s sleeve: a box four texels wide (three on a slim arm) around the arm, a quarter texel out.
fn sleeve(left: bool, slim: bool) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let width = if slim { 3.0 } else { 4.0 };
    let from = [if left { -1.0 } else { 1.0 - width }, -2.0, -2.0];
    let at = if left { [48, 48] } else { [40, 32] };
    let cube = CubeListBuilder::create().tex_offs(at[0], at[1]).add_box_with(from, [width, 12.0, 4.0], CubeDeformation::new(0.25));
    let (x, turn) = if left { (5.0, -0.1) } else { (-5.0, 0.1) };
    let mut pose = PartPose::default().translated(x, 2.0, 0.0);
    pose.z_rot = turn;
    let root = mesh.root();
    mesh.add_or_replace_child(root, "sleeve", cube, pose);
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// `NetheriteBacktankFirstPersonRenderer`: with a netherite backtank on, the bare arm wears its sleeve instead of the skin.
pub(crate) fn render_arm(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderArmEvent<'_>) -> mod_api::Flow {
    let Some(me) = host.local_player().map(|player| player.entity()) else { return mod_api::Flow::Continue };
    if worn(host, me).is_none_or(|worn| worn & NETHERITE == 0) {
        return mod_api::Flow::Continue;
    }
    let slim = host.player_skin(me).is_some_and(|skin| skin.slim);
    event.draw.unlit(true);
    let drawn = event.draw.model_part(&sleeve(event.left, slim), SLEEVE, 0xFF_FFFF);
    event.draw.unlit(false);
    if drawn { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}

pub(crate) fn register_entity_layers(event: &mut mod_api::RegisterEntityLayersEvent<'_>) {
    use mod_api::{LayerTarget, PlayerModel};
    let layer = Arc::new(Tank);
    for model in [PlayerModel::Wide, PlayerModel::Slim] {
        let _ = event.layers.add(LayerTarget::Player(model), layer.clone());
    }
    for kind in HUMANOIDS {
        let _ = event.layers.add(LayerTarget::Entity(kind.into()), layer.clone());
    }
}

pub(crate) fn register_entity_render_state_modifiers(event: &mut mod_api::RegisterEntityRenderStateModifiersEvent<'_>) {
    for kind in HUMANOIDS.into_iter().chain(["minecraft:player"]) {
        event.modifiers.register(kind.into(), Arc::new(Reads));
    }
}
