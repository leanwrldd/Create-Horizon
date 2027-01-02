//! What an item looks like where machines show it: whether its model is a solid one (`BakedModel.isGui3d`), and how it lies on a
//! belt, a depot and the like (`rules::lying_item`).
//!
//! The game doesn't say whether a model is solid, so the item's own files are read: a model that ends in
//! `builtin/generated` is a flat picture.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};

use create_kinetics::rules::held_item::flat_block_item;
use create_kinetics::rules::lying_item::{self as rules, JavaRandom, Look};
use create_kinetics::rules::package::is_package;
use mod_api::serde_json::{self, Value};

use crate::compat::{BlockEntityDraw, DisplayContext, Hooks, Host, ItemStack};

/// A module of shared code: no hooks of its own.
struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];
const ORIGIN: [f32; 3] = [0.0; 3];

// --- solid or flat ---------------------------------------------------------------------------------------------

fn split(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

/// What an item definition shows in an item frame, a belt's view of it: a model's name, or a solid of the game's own.
enum Leaf<'a> {
    Model(&'a str),
    Special,
}

fn leaf(model: &Value) -> Option<Leaf<'_>> {
    let kind = split(model.get("type")?.as_str()?).1;
    match kind {
        "model" => Some(Leaf::Model(model.get("model")?.as_str()?)),
        "special" => Some(Leaf::Special),
        "composite" => model.get("models")?.as_array()?.iter().find_map(leaf),
        "condition" => leaf(model.get("on_false")?),
        "select" => {
            let shown = |case: &&Value| match case.get("when") {
                Some(Value::Array(list)) => list.iter().any(|when| when == "fixed"),
                Some(when) => when == "fixed",
                None => false,
            };
            let case = model.get("cases")?.as_array()?.iter().find(shown).and_then(|case| case.get("model"));
            leaf(case.or_else(|| model.get("fallback"))?)
        }
        "range_dispatch" => {
            let first = || model.get("entries")?.as_array()?.first()?.get("model");
            leaf(model.get("fallback").or_else(first)?)
        }
        _ => None,
    }
}

/// Whether `item`'s model is solid; None where its files can't be read.
fn model_is_solid(read: &dyn Fn(&str) -> Option<Value>, item: &str) -> Option<bool> {
    let (namespace, name) = split(item);
    let definition = read(&format!("assets/{namespace}/items/{name}.json"))?;
    let mut model = match leaf(definition.get("model")?)? {
        Leaf::Special => return Some(true),
        Leaf::Model(name) => name.to_owned(),
    };
    for _ in 0..32 {
        let (namespace, path) = split(&model);
        if path.starts_with("builtin/") {
            return Some(path != "builtin/generated");
        }
        let file = read(&format!("assets/{namespace}/models/{path}.json"))?;
        if file.get("elements").and_then(Value::as_array).is_some_and(|boxes| !boxes.is_empty()) {
            return Some(true);
        }
        let Some(parent) = file.get("parent").and_then(Value::as_str) else { return Some(true) };
        model = parent.to_owned();
    }
    None
}

static LOOKS: LazyLock<Mutex<HashMap<String, Look>>> = LazyLock::new(Mutex::default);

/// How `stack` looks. Worked out once for each item.
pub(crate) fn look(host: &dyn Host, stack: &ItemStack) -> Look {
    if let Some(known) = LOOKS.lock().unwrap_or_else(PoisonError::into_inner).get(&*stack.item) {
        return *known;
    }
    let files = host.client_resources();
    let read = |path: &str| files.read(path).and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let solid = model_is_solid(&read, &stack.item);
    let tagged = |tag: &str| host.server_item_in_tag(stack, tag).ok();
    let (upright, flat) = (tagged("create:upright_on_belt"), tagged("create:not_upright_on_belt"));
    let look = Look {
        // By its name, where the files don't say.
        solid: solid.unwrap_or_else(|| host.default_state(&stack.item).is_some() && !flat_block_item(&stack.item)),
        upright: (upright == Some(true) || rules::holds_fluid(&stack.item)) && flat != Some(true),
        package: is_package(&stack.item),
    };
    // Tags that haven't come from the server yet are asked for again.
    if solid.is_some() && upright.is_some() {
        LOOKS.lock().unwrap_or_else(PoisonError::into_inner).insert(stack.item.to_string(), look);
    }
    look
}

/// `BakedModel.isGui3d` for `stack`'s model.
pub(crate) fn solid(host: &dyn Host, stack: &ItemStack) -> bool {
    look(host, stack).solid
}

// --- its shadow on a belt ---------------------------------------------------------------------------------------

const SHADOW: &str = "create:item_shadow";
/// Whether the shadow's picture was made, or refused.
static SHADOW_TRIED: AtomicBool = AtomicBool::new(false);

/// Makes the shadow's picture once the client runs. It outlives a resource reload.
pub(crate) fn client_tick(host: &mut dyn mod_api::ClientHost) {
    if SHADOW_TRIED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Ok(id) = mod_api::Identifier::parse(SHADOW) {
        // Refused, items ride without one.
        let _ = host.create_dynamic_texture(&id, rules::SHADOW_SIDE, rules::SHADOW_SIDE, &rules::shadow_picture());
    }
}

/// `ShadowRenderHelper.renderShadow` under what lies at the pose in force. A Ponder scene goes without: the game draws such a
/// picture's quads there with the item atlas instead.
pub(crate) fn draw_shadow(host: &dyn Host, draw: &mut BlockEntityDraw) {
    if draw.in_scene {
        return;
    }
    let (Some(client), Ok(id)) = (host.new_client(), mod_api::Identifier::parse(SHADOW)) else { return };
    let (r, y) = (rules::SHADOW_RADIUS, rules::SHADOW_LIFT);
    let corners = [[-r, y, -r], [-r, y, r], [r, y, r], [r, y, -r]];
    let kind = client.render_assets().entity_translucent(&id);
    draw.ctx().textured_quad(kind, corners, [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], 0xFF_FFFF);
}

// --- lying on something ----------------------------------------------------------------------------------------

/// The way from the viewer to the point drawn at, as the pose in force counts it.
fn from_viewer(host: &dyn Host, draw: &BlockEntityDraw) -> Option<[f64; 3]> {
    if draw.in_scene {
        return Some(rules::scene_view(draw.scene_yaw));
    }
    let point = |at: [f32; 3]| draw.place(at).map(|(point, _)| point);
    let here = point(ORIGIN)?;
    let eye = host.new_client()?.camera()?.position;
    let away = [0, 1, 2].map(|i| here[i] - eye[i]);
    let along = |to: [f64; 3]| {
        let axis = [0, 1, 2].map(|i| to[i] - here[i]);
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        dot(away, axis) / dot(axis, axis).max(1e-9)
    };
    Some([along(point([1.0, 0.0, 0.0])?), along(point([0.0, 1.0, 0.0])?), along(point([0.0, 0.0, 1.0])?)])
}

/// How far the viewer is, for what is drawn only from near by.
pub(crate) fn distance(host: &dyn Host, draw: &BlockEntityDraw) -> f64 {
    from_viewer(host, draw).map_or(0.0, |way| way.iter().map(|v| v * v).sum::<f64>().sqrt())
}

/// Turns the pose so that an upright item faces the viewer.
pub(crate) fn face_viewer(host: &dyn Host, draw: &mut BlockEntityDraw) {
    let turn = from_viewer(host, draw).map_or(180.0, rules::facing_viewer);
    draw.rotate_about(UP, turn, ORIGIN);
}

/// `DepotRenderer.renderItem`: `stack` lying at the pose in force, turned by `angle` degrees. True when it has to be drawn
/// again each frame, as it faces the viewer.
pub(crate) fn draw_on_depot(host: &dyn Host, draw: &mut BlockEntityDraw, stack: &ItemStack, angle: f32, r: &mut JavaRandom) -> bool {
    let look = look(host, stack);
    draw.push();
    draw.rotate_about(UP, angle, ORIGIN);
    if look.upright {
        face_viewer_turned(host, draw, angle);
        draw.translate([0.0, 3.0 / 32.0, -1.0 / 16.0]);
    }
    for i in 0..=rules::more_copies(stack.count) {
        draw.push();
        if look.solid {
            let x = r.next_float() * 0.0625 * i as f32;
            let z = r.next_float() * 0.0625 * i as f32;
            draw.translate([x, 0.0, z]);
        }
        if look.package {
            draw.translate([0.0, 0.25, 0.0]);
            draw.scale([1.5; 3]);
        } else {
            draw.scale([0.5; 3]);
        }
        if !look.solid && !look.upright {
            draw.translate([0.0, -3.0 / 16.0, 0.0]);
            draw.rotate_about([1.0, 0.0, 0.0], 90.0, ORIGIN);
        }
        host.draw_item(draw, stack, DisplayContext::Fixed, None, 0);
        draw.pop();
        next_copy(draw, look);
    }
    draw.pop();
    look.upright
}

/// [`face_viewer`] as Create has it after a turn of `angle`: the turn is added, not undone.
fn face_viewer_turned(host: &dyn Host, draw: &mut BlockEntityDraw, angle: f32) {
    draw.rotate_about(UP, -angle, ORIGIN);
    face_viewer(host, draw);
    draw.rotate_about(UP, angle, ORIGIN);
}

/// Moves the pose on to a stack's next copy.
pub(crate) fn next_copy(draw: &mut BlockEntityDraw, look: Look) {
    if look.upright {
        draw.translate([0.0, 0.0, -1.0 / 16.0]);
        return;
    }
    if !look.solid {
        draw.rotate_about(UP, 10.0, ORIGIN);
    }
    draw.translate([0.0, if look.solid { 1.0 / 64.0 } else { 1.0 / 16.0 }, 0.0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_in(files: &[(&str, &str)], item: &str) -> Option<bool> {
        let read = |path: &str| {
            files.iter().find(|(name, _)| *name == path).and_then(|(_, text)| serde_json::from_str(text).ok())
        };
        model_is_solid(&read, item)
    }

    #[test]
    fn a_models_parents_say_whether_it_is_solid() {
        let files = [
            ("assets/minecraft/items/stone.json", r#"{"model":{"type":"minecraft:model","model":"minecraft:block/stone"}}"#),
            ("assets/minecraft/models/block/stone.json", r#"{"parent":"minecraft:block/cube"}"#),
            ("assets/minecraft/models/block/cube.json", r#"{"elements":[{}]}"#),
            ("assets/minecraft/items/hopper.json", r#"{"model":{"type":"minecraft:model","model":"minecraft:item/hopper"}}"#),
            ("assets/minecraft/models/item/hopper.json", r#"{"parent":"minecraft:item/generated"}"#),
            ("assets/minecraft/models/item/generated.json", r#"{"parent":"builtin/generated"}"#),
            (
                "assets/minecraft/items/spyglass.json",
                r#"{"model":{"type":"minecraft:select","cases":[{"model":{"type":"minecraft:model","model":"item/hopper"},"when":["gui","fixed"]}],"fallback":{"type":"minecraft:model","model":"block/stone"}}}"#,
            ),
            ("assets/minecraft/items/shield.json", r#"{"model":{"type":"minecraft:condition","on_false":{"type":"minecraft:special"}}}"#),
        ];
        assert_eq!(solid_in(&files, "minecraft:stone"), Some(true));
        assert_eq!(solid_in(&files, "minecraft:hopper"), Some(false));
        assert_eq!(solid_in(&files, "minecraft:spyglass"), Some(false));
        assert_eq!(solid_in(&files, "minecraft:shield"), Some(true));
        assert_eq!(solid_in(&files, "minecraft:nothing"), None);
    }
}
