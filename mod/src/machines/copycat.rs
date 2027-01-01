//! The Copycat Step and Copycat Panel (`CopycatBlock`, `CopycatBlockEntity`, `CopycatStepBlock`,
//! `CopycatPanelBlock`, `CopycatModel`). Every rule is in `create_kinetics::rules::copycat`; this
//! keeps the material in the block entity and applies the clicks; its look is `copycat_look.rs`.
//!
//! How it is stored: as in Create, the block entity holds `Material` (a block state as
//! `NbtUtils.writeBlockState` writes it: `Name` and `Properties`) and `Item` (the stack used up);
//! none means the Copycat Base. The material is sent to clients in the update tag.
//!
//! Known differences from Create, for the README:
//! - Which blocks are taken is a baked list, and the material's connected textures (`getAppearance`) aren't joined. Its
//!   light, sounds, hardness and the rest are `copycat_props.rs`.
//! - The item is returned when a player breaks the Copycat (not in
//!   Creative) or an explosion does; a block removed another way keeps it.

use create_kinetics::rules::contraption::State;
use create_kinetics::rules::copycat::{self as rules, Click, Material, PANEL, STEP};
use create_kinetics::rules::copycat_material as material_rules;
use create_kinetics::rules::girder::hit_from_centre;
use create_kinetics::{Dir, Pos, looking};
use crate::compat::{
    BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound,
    DestroyBlockEvent, EquipmentSlot, Flow, Hooks, Host, ItemStack, LevelHost, LootDropsEvent,
    PlaceBlockEvent, StateForPlacementEvent, Tag, UseItemOnEvent,
};

use crate::util;

const MATERIAL: &str = "Material";
const ITEM: &str = "Item";
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;

struct Copycats;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Copycats)
}

fn is_mine(block: &str) -> bool {
    block == STEP || block == PANEL
}

// --- the material in NBT -----------------------------------------------------------------------

fn material_tag(material: &Material) -> Tag {
    let mut properties = Compound::new();
    for (key, value) in &material.props {
        properties.insert(key.as_str().into(), Tag::String(value.as_str().into()));
    }
    let mut tag = Compound::new();
    tag.insert("Name".into(), Tag::String(material.block.as_str().into()));
    tag.insert("Properties".into(), Tag::Compound(properties));
    Tag::Compound(tag)
}

pub(super) fn material_of(nbt: &Compound) -> Material {
    let Some(Tag::Compound(tag)) = util::get(nbt, MATERIAL) else {
        return Material::base();
    };
    let Some(Tag::String(name)) = util::get(tag, "Name") else {
        return Material::base();
    };
    let mut material = Material { block: name.to_string_lossy().to_string(), props: Vec::new() };
    if let Some(Tag::Compound(saved)) = util::get(tag, "Properties") {
        for (key, value) in saved.iter() {
            if let Tag::String(value) = value {
                material = material.with(&key.to_string_lossy(), &value.to_string_lossy());
            }
        }
    }
    material
}

/// The item its material was made from, of the copycat with this saved data.
pub(super) fn held(block: &str, nbt: &Compound) -> Option<ItemStack> {
    let mine = is_mine(block) && material_of(nbt).is_custom();
    mine.then(|| util::get(nbt, ITEM).and_then(util::stack_of)).flatten()
}

fn read(host: &dyn Host, pos: Pos) -> (Material, Option<ItemStack>) {
    let Some(entity) = host.mod_block_entity(pos) else {
        return (Material::base(), None);
    };
    let item = util::get(&entity.nbt, ITEM).and_then(util::stack_of);
    (material_of(&entity.nbt), item)
}

/// `setMaterial`: a new kind of material lies as the first Copycat beside it does that has it and is in the same state.
fn joined(host: &dyn Host, pos: Pos, material: Material) -> Material {
    let look = |at| (host.block(at), ["facing", "half", "waterlogged"].map(|key| host.block_property(at, key).map(|v| v.to_string())));
    let state = look(pos);
    let beside = |[x, y, z]: Pos| {
        let at = [pos[0] + x, pos[1] + y, pos[2] + z];
        (look(at) == state).then(|| read(host, at).0)
    };
    let neighbours: Vec<Material> = material_rules::NEIGHBOURS.into_iter().filter_map(beside).collect();
    material_rules::joined(&read(host, pos).0, material, &neighbours)
}

/// The block whose fan tags count for `block` at `pos`: a Copycat's is its material's (`AirCurrent.getFlowLimit`).
pub(super) fn seen_as(host: &dyn Host, pos: Pos, block: String) -> String {
    if is_mine(&block) { read(host, pos).0.block } else { block }
}

/// `BearingContraption.getSailBlock`: a Copycat Panel in a windmill is its material.
pub(super) fn sail_block(host: &dyn Host, pos: Pos, state: &State) -> State {
    if state.name == PANEL { State::new(&read(host, pos).0.block) } else { state.clone() }
}

fn write(host: &mut dyn Host, pos: Pos, material: &Material, item: Option<&ItemStack>) {
    host.change_mod_block_entity(pos, &mut |entity| {
        if material.is_custom() {
            entity.nbt.insert(MATERIAL.into(), material_tag(material));
        } else {
            util::remove(&mut entity.nbt, MATERIAL);
        }
        match item {
            Some(item) => {
                entity.nbt.insert(ITEM.into(), util::stack_tag(item));
            }
            None => {
                if material.is_custom() && util::has(&entity.nbt, ITEM) {
                    return;
                }
                util::remove(&mut entity.nbt, ITEM);
            }
        }
    });
    host.block_entity_sync(pos);
    super::copycat_look::resend_beside(host, pos);
    relight(host, pos);
}

fn relight(host: &mut dyn Host, pos: Pos) {
    let dimension = host.dimension().to_owned();
    super::copycat_props::relight(host.new_server(), &dimension, pos);
}

// --- the hooks ---------------------------------------------------------------------------------

impl Hooks for Copycats {
    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        is_mine(event.block).then(|| (event.block.to_owned(), Compound::new()))
    }

    /// The material, an empty compound for none so a client that had one drops it.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        if !is_mine(&event.entity.id) {
            return None;
        }
        let material = material_of(&event.entity.nbt);
        let mut tag = Compound::new();
        tag.insert(
            MATERIAL.into(),
            if material.is_custom() { material_tag(&material) } else { Tag::Compound(Compound::new()) },
        );
        let beside = super::copycat_look::BESIDE;
        tag.insert(beside.into(), Tag::Int(util::int(&event.entity.nbt, beside)));
        Some(tag)
    }

    /// `CopycatModel`: the material in the Copycat's shape.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if !is_mine(event.block) {
            return;
        }
        let state = event.state;
        let Some(facing) = host.block_state_property(state, "facing").and_then(Dir::from_name) else {
            return;
        };
        let (panel, shape) = if event.block == PANEL {
            (Some(facing), rules::panel_box(facing))
        } else {
            (None, rules::step_box(facing, host.block_state_property(state, "half") == Some("top")))
        };
        let material = material_of(&event.entity.nbt);
        super::copycat_props::drawn(host.new_host(), event.pos, &material);
        let own = super::copycat_look::shape_of(event.block, |key| host.block_state_property(state, key).map(|value| value.to_string()));
        if own.is_some_and(|own| super::copycat_look::draw(host, &mut *event.draw, event.pos, own, &material)) {
            event.draw.keep();
            return;
        }
        for part in rules::draw_plan(panel, shape, &material) {
            let props: Vec<(&str, &str)> = part.props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            event.draw.push();
            event.draw.translate(part.translate);
            event.draw.scale(part.scale);
            host.draw_block(&mut *event.draw, &part.block, &props);
            event.draw.pop();
        }
        // It depends on its state and material only.
        event.draw.keep();
    }

    /// `CopycatStepBlock.getStateForPlacement`, `CopycatPanelBlock.getStateForPlacement`.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if context.item == STEP {
            let (top, facing) = rules::step_placement(
                rules::horizontal_of_yaw(context.yaw),
                util::dir(context.face),
                context.hit.y - f64::from(context.pos.y),
            );
            let state = level.state_with_property(event.state, "half", if top { "top" } else { "bottom" })?;
            return level.state_with_property(state, "facing", facing.name()).map(Some);
        }
        if context.item == PANEL {
            let facing = rules::panel_placement(looking(context.yaw, context.pitch));
            return level.state_with_property(event.state, "facing", facing.name()).map(Some);
        }
        None
    }

    /// `CopycatBlock.setPlacedBy`: an item in the off hand becomes the material.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        let item = &*event.stack.item;
        if item != STEP && item != PANEL {
            return;
        }
        let Some(player) = host.acting_player() else {
            return;
        };
        let Some(offhand) = host.player_equipment(player.uuid, EquipmentSlot::OffHand) else {
            return;
        };
        let face = looking(player.yaw, player.pitch);
        let Some(material) = rules::accepted(&offhand.item, Some(face), item == PANEL) else {
            return;
        };
        if read(&*host, event.pos).0.is_custom() {
            return;
        }
        let material = joined(&*host, event.pos, material);
        let used = ItemStack::new(&offhand.item, 1);
        write(host, event.pos, &material, Some(&used));
        if player.game_mode != util::CREATIVE {
            host.take_items(&offhand.item, 1);
        }
    }

    /// `CopycatBlock.useItemOn` and `onWrenched`.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        let block = host.block(pos);
        if !is_mine(&block) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let item = event.stack.item.to_string();
        if item == util::WRENCH {
            // Sneaking picks the block up, which gives the item back; otherwise the material is reset.
            if player.sneaking {
                return util::wrench(host, pos, |_| {});
            }
            let (material, used) = read(&*host, pos);
            if !material.is_custom() {
                return Flow::Cancel;
            }
            if player.game_mode != util::CREATIVE
                && let Some(used) = used
                && let Some(rest) = host.give_stack(player.uuid, used)
            {
                util::spawn_item(host, util::centre(pos), &rest, [0.0; 3], 10);
            }
            host.change_mod_block_entity(pos, &mut |entity| {
                util::remove(&mut entity.nbt, MATERIAL);
                util::remove(&mut entity.nbt, ITEM);
            });
            host.block_entity_sync(pos);
            relight(host, pos);
            return Flow::Cancel;
        }
        if player.sneaking {
            return Flow::Continue;
        }
        let Some(face) = Dir::from_normal(event.face) else {
            return Flow::Continue;
        };
        let panel = block == PANEL;
        let eye = [player.position[0], player.position[1] + f64::from(player.eye_height), player.position[2]];
        let hit_y = hit_from_centre(eye, player.yaw, player.pitch, pos, face)[1] + 0.5;
        let applied = rules::accepted(&item, Some(face), panel).map(|m| {
            let facing = util::facing(&*host, pos, "facing").unwrap_or(Dir::Up);
            rules::prepare_material(m, facing, hit_y, rules::horizontal_of_yaw(player.yaw))
        });
        let (current, _) = read(&*host, pos);
        match rules::click(&current, applied) {
            Click::Pass => Flow::Continue,
            Click::Cycle(turned) => {
                write(host, pos, &turned, None);
                host.play_sound("minecraft:entity.item_frame.add_item", util::centre(pos), BLOCKS, 0.75, 0.95);
                Flow::Cancel
            }
            Click::Set(material) => {
                let material = joined(&*host, pos, material);
                write(host, pos, &material, Some(&ItemStack::new(&item, 1)));
                let sound = super::copycat_props::place_sound(host.new_host(), &material);
                host.play_sound(sound.as_deref().unwrap_or("minecraft:block.stone.place"), util::centre(pos), BLOCKS, 1.0, 0.75);
                if player.game_mode != util::CREATIVE {
                    host.take_items(&item, 1);
                }
                Flow::Cancel
            }
        }
    }

    /// `CopycatBlock.onRemove`: the item used up pops out where the block was (`playerWillDestroy`
    /// forgets it in Creative).
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        let pos = event.pos;
        if !is_mine(&host.block(pos)) {
            return Flow::Continue;
        }
        let creative = host.acting_player().is_some_and(|p| p.game_mode == util::CREATIVE);
        if !creative && let (material, Some(used)) = read(&*host, pos) && material.is_custom() {
            util::spawn_item(host, util::centre(pos), &used, [0.0; 3], 10);
        }
        Flow::Continue
    }

    /// The same for an explosion, which breaks the block through its loot table.
    fn loot_drops(&self, host: &mut dyn Host, event: &mut LootDropsEvent<'_>) {
        let context = event.context;
        let Some((pos, _)) = context.block else {
            return;
        };
        if context.player.is_some() || context.explosion.is_none() || !is_mine(&host.block(pos)) {
            return;
        }
        if let (material, Some(used)) = read(&*host, pos)
            && material.is_custom()
        {
            event.drops.push(used);
        }
    }
}
