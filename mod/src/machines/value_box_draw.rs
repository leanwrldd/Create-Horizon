//! What a player sees of value boxes (`ValueBox`, `ValueBoxRenderer`, `ScrollValueRenderer`, `FilteringRenderer`,
//! `ValueSettingsClient.render`): the filter item on its slot (always), and, while a block with boxes is looked at,
//! each box's content (its number, its option's name, its filter's amount), an outline on the box the crosshair is
//! on, and the label and hint at the bottom of the screen. The positions and what a box holds are the rules in
//! `create_kinetics::rules::value_box*`; this only reads the client's world and draws.
//!
//! Known differences from Create, for the README:
//! - What lies on a box is made of copies of flat models over Create's own icon sheet and the game's font sheet
//!   (`rules::value_box_face`), so a font from a resource pack that isn't in `font/ascii` doesn't show on it.
//! - The filter item is drawn with the box's own pose as Create's renderer does (`ValueBoxRenderer`); the glint of an
//!   enchanted item is frozen and the hover fade of the hint is a plain on and off.
//! - The checkered face highlight of Create's filter box (`AllSpecialTextures.THIN_CHECKERED`) isn't drawn.

use create_kinetics::rules::value_box::{Pose, Props};
use create_kinetics::rules::value_box_blocks::{self as table, BoxDef, Kind};
use create_kinetics::rules::value_box_board::{self as board, Behaviour, Values};
use create_kinetics::rules::value_box_face::{self as face, Held};
use create_kinetics::{Axis, Dir, Pos};
use crate::compat::{
    BlockEntitySubmitEvent, DisplayContext, Hooks, Host, HudEvent, ItemStack, NativeScreenKind, StandaloneModelsEvent,
    WorldPrimitivesEvent,
};

use super::value_box::{self as vb, Hit};

struct Draw;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Draw)
}

/// The block the crosshair is on, with where.
#[derive(Clone, Debug)]
pub struct Looked {
    pub pos: Pos,
    pub block: String,
    pub hit: Hit,
}

/// `mc.hitResult` of a block with value boxes.
pub fn looked_at(host: &dyn Host) -> Option<Looked> {
    let client = host.client_state()?;
    if client.screen != NativeScreenKind::Playing {
        return None;
    }
    let target = host.crosshair_block()?;
    let block = host.block(target.pos);
    if !table::has_boxes(&block) {
        return None;
    }
    let pos = target.pos;
    let side = Dir::from_normal(target.face)?;
    let local = [0, 1, 2].map(|i| target.point[i] - f64::from(pos[i]));
    Some(Looked { pos, block, hit: Hit { side, local } })
}

/// One box of the looked-at block as it is drawn.
pub struct Shown {
    pub def: &'static BoxDef,
    pub pose: Pose,
    /// The crosshair is on it.
    pub hovered: bool,
    pub values: Values,
    pub filter: Option<ItemStack>,
    /// `FilteringBehaviour.isCountVisible`.
    pub counts: bool,
}

/// The boxes of the looked-at block that are there on the face looked at.
pub fn shown(host: &dyn Host, looked: &Looked) -> Vec<Shown> {
    let side = looked.hit.side;
    vb::with_props(host, looked.pos, &looked.block, |p, nbt| {
        let Some(nbt) = nbt else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for def in table::boxes(&looked.block) {
            // `onlyVisibleWithWrench`.
            if def.needs_wrench && host.own_main_hand().as_deref() != Some(crate::util::WRENCH) {
                continue;
            }
            if !(def.active)(p) || !def.slot.exists(p, side) {
                continue;
            }
            let Some(pose) = def.slot.pose(p, side) else {
                continue;
            };
            let values = vb::values_of(host, nbt, def, side);
            out.push(Shown {
                def,
                pose,
                hovered: def.slot.test_hit(p, side, looked.hit.local),
                counts: vb::takes_board(def, p, &values),
                filter: def.is_filter().then(|| vb::filter_item(nbt, def, side)).flatten(),
                values,
            });
        }
        out
    })
}

/// A language key in the player's language (the key itself where the package lacks it, as Minecraft shows it).
fn say(host: &dyn Host, key: &str) -> String {
    super::goggles::lang(host).translate(key, &[])
}

/// `ValueSettingsClient.showHoverTip`: a box's label and what a click does, as language keys.
pub(super) fn hover_tip(host: &mut dyn Host, event: &mut HudEvent<'_>, keys: &[&str]) {
    let Some(client) = host.client_state() else {
        return;
    };
    if client.screen != NativeScreenKind::Playing || client.gui_hidden {
        return;
    }
    let (w, h) = (client.gui_size[0], client.gui_size[1]);
    let mut y = h - 75.0 - keys.len() as f32 * 12.0;
    for (i, key) in keys.iter().enumerate() {
        let line = say(&*host, key);
        let width = host.text_width(&line);
        let rgb = if i == 0 { 0xFB_DC7D } else { 0xFF_FFFF };
        host.text(event.batch, &line, [(w - width) / 2.0, y], rgb, true);
        y += 12.0;
    }
}

// --- the world --------------------------------------------------------------------------------------------

/// What a filter slot holds, for where its amount is written.
fn held(host: &dyn Host, filter: Option<&ItemStack>) -> Held {
    match filter {
        None => Held::Empty,
        Some(stack) if super::filter::is_filter_item(&stack.item) => Held::Filter,
        Some(stack) if host.default_state(&stack.item).is_some() => Held::Block,
        Some(_) => Held::Flat,
    }
}

impl Hooks for Draw {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(face::models());
    }

    /// `ScrollValueRenderer.tick` and `FilteringRenderer.tick`: the boxes of the block looked at.
    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        if !host.window() || host.sneaking() {
            return;
        }
        let Some(looked) = looked_at(host) else {
            return;
        };
        let origin = [f64::from(looked.pos[0]), f64::from(looked.pos[1]), f64::from(looked.pos[2])];
        let advance = |c: char| f64::from(host.text_width(c.encode_utf8(&mut [0; 4])));
        // Only the first box the crosshair is on is highlighted.
        let mut found = false;
        for item in shown(host, &looked) {
            let tint = item.def.slot.override_color();
            let mut copies = Vec::new();
            if item.hovered && !found {
                found = true;
                // `wideOutline`: every scroll value, and a filter slot that holds something.
                copies.push(face::outline(&item.pose, !item.def.is_filter() || item.filter.is_some()));
            }
            match item.def.kind {
                Kind::Value { behaviour: Behaviour::Options { options }, .. } => {
                    let icon = usize::try_from(item.values.scroll).ok().and_then(|i| options.get(i));
                    copies.extend(icon.and_then(|key| face::icon_of(key)).map(|icon| face::option(&item.pose, icon, tint)));
                }
                Kind::Value { behaviour, .. } => {
                    copies.extend(face::number(&item.pose, &board::box_text(behaviour, &item.values), &advance, tint));
                }
                Kind::Filter { .. } => {
                    let label = board::count_label(item.counts, &item.values);
                    copies.extend(face::amount(&item.pose, &label, held(host, item.filter.as_ref()), &advance));
                }
            }
            for copy in copies {
                event.primitives.model(copy.model, origin, copy.transform, copy.color);
            }
        }
    }

    /// `ValueSettingsClient.render`: the label of the box looked at and what to do with it.
    fn hud(&self, host: &mut dyn Host, event: &mut HudEvent<'_>) {
        if !host.window() || host.sneaking() {
            return;
        }
        let Some(looked) = looked_at(&*host) else {
            return;
        };
        let Some(item) = shown(&*host, &looked).into_iter().find(|item| item.hovered) else {
            return;
        };
        let mut lines = vec![item.def.label()];
        match item.def.kind {
            Kind::Value { .. } => lines.push("create.gui.value_settings.hold_to_edit"),
            Kind::Filter { .. } => {
                let tip = if item.filter.is_none() {
                    "create.logistics.filter.click_to_set"
                } else {
                    "create.logistics.filter.click_to_replace"
                };
                lines.push(tip);
                if item.counts {
                    lines.push("create.logistics.filter.hold_to_set_amount");
                }
            }
        }
        hover_tip(host, event, &lines);
    }

    /// `FilteringRenderer.renderOnBlockEntity`: the filter item on its slot, drawn with the slot's own pose.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        let defs = table::boxes(event.block);
        if !defs.iter().any(BoxDef::is_filter) {
            return;
        }
        let nbt = &event.entity.nbt;
        let mut drawn = false;
        for def in defs.iter().filter(|def| def.is_filter()) {
            let sides: &[Dir] = if def.slot.sided() { &Dir::ALL } else { &[Dir::Up] };
            for &side in sides {
                let Some(stack) = vb::filter_item(nbt, def, side) else {
                    continue;
                };
                let pose = vb::with_state_nbt(host, event.state, event.pos, event.block, Some(nbt), |p: &Props| {
                    if (def.active)(p) && def.slot.exists(p, side) { def.slot.pose(p, side) } else { None }
                });
                let Some(pose) = pose else {
                    continue;
                };
                if !drawn {
                    // Over the block's own drawing, which stays as it was.
                    event.draw.still();
                    drawn = true;
                }
                draw_filter(host, event, &pose, &stack);
            }
        }
    }
}

/// `ValueBoxRenderer.renderItemIntoValueBox`: the box's pose, then the item at a flat item's half size (a block item
/// at the box's size) nudged to the front for the few thin blocks Create names.
fn draw_filter(host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>, pose: &Pose, stack: &ItemStack) {
    let block_item = host.default_state(&stack.item).is_some();
    let scale = (if block_item { 1.0 } else { 0.5 }) + 1.0 / 64.0;
    let nudge = if nudged(&stack.item) { -0.1 } else { 0.0 };
    let z = (if block_item { 0.0 } else { -0.15 }) + nudge;
    let draw = &mut *event.draw;
    draw.push();
    draw.translate([pose.offset[0] as f32, pose.offset[1] as f32, pose.offset[2] as f32]);
    for (axis, degrees) in &pose.rotations {
        let vector = match axis {
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => [0.0, 1.0, 0.0],
            Axis::Z => [0.0, 0.0, 1.0],
        };
        draw.rotate_about(vector, *degrees as f32, [0.0; 3]);
    }
    draw.scale([pose.scale as f32; 3]);
    draw.scale([scale as f32; 3]);
    draw.translate([0.0, 0.0, z as f32]);
    host.draw_item(draw, stack, DisplayContext::Fixed, None, 0);
    draw.pop();
}

/// `ValueBoxRenderer.customZOffset`: the block items Create pulls a tenth forward (shafts, fences, buttons, end rods).
fn nudged(item: &str) -> bool {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    item == "create:shaft"
        || item == "create:powered_shaft"
        || name.ends_with("_fence")
        || name.ends_with("_button")
        || name == "end_rod"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thin_blocks_are_nudged() {
        assert!(nudged("create:shaft"));
        assert!(nudged("minecraft:oak_fence"));
        assert!(nudged("minecraft:stone_button"));
        assert!(nudged("minecraft:end_rod"));
        assert!(!nudged("minecraft:stone"));
    }
}
