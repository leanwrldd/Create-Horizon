//! Create's sliding doors (`SlidingDoorBlock`, `SlidingDoorBlockEntity`, `SlidingDoorRenderer`): the Andesite, Brass, Copper, Train
//! and Framed Glass Door. The rules are `create_kinetics::rules::sliding_door`, and `rules::trains::train_doors` for the pairs.
//!
//! - The blocks are vanilla's iron door with one more state, `visible`. The iron door has the sounds Create plays, follows redstone and
//!   lets a villager through, but doesn't open by hand: that is here, for both leaves of a double door.
//! - The game sets `open` by itself for redstone and villagers. The door's tick then hides its model (`visible`), makes the other
//!   leaf follow and shows the model again, with a thud, once the door has shut.
//! - `visible=false` and `open=true` have an empty model: the lower half's block entity draws the door. An open door on a structure
//!   (a train, an elevator, a schematic) is drawn here too ([`draw_carried`]), on its way as well unless it's in a schematic.
//!
//! Known differences from Create: a click shows once the server has answered, and a door that is assembled while it is still
//! shutting keeps the open door's collision until it is opened again.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;

use create_kinetics::rules::contraption::State;
use create_kinetics::rules::sliding_door::{self as rules, Leaf, Op, Power};
use create_kinetics::rules::trains::train_doors::{double_door_pos, is_double_door, is_sliding_door};
use create_kinetics::{Dir, Pos};

use super::diodes_signal::hands_empty;
use crate::compat::{
    BlockEntityDraw, BlockEntityEvent, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    Compound, Flow, Hooks, Host, RightClickBlockEvent, StandaloneModelsEvent, Tag,
};
use crate::util;

/// How far the door has gone (`animation`), saved while it isn't shut.
const VALUE: &str = "Value";
/// The redstone the door last followed: 1 its own, 2 of either leaf.
const POWER: &str = "Power";
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;

struct Doors;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Doors)
}

fn flag(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// The door at `pos`, or `None` for any other block.
fn door_at(host: &dyn Host, pos: Pos) -> Option<State> {
    let name = host.block(pos);
    if !is_sliding_door(&name) {
        return None;
    }
    let mut state = State::new(&name);
    for key in ["facing", "half", "hinge", "open", "powered", "visible"] {
        state.set(key, &host.block_property(pos, key)?);
    }
    Some(state)
}

fn upper(state: &State) -> bool {
    state.get("half") == Some("upper")
}

/// Opens or shuts both halves of the leaf whose half `state` is at `pos`; opening hides the model.
fn set_leaf(host: &mut dyn Host, pos: Pos, state: &State, open: bool) {
    let other = [pos[0], pos[1] + if upper(state) { -1 } else { 1 }, pos[2]];
    for at in [pos, other] {
        if host.block(at) != state.name {
            continue;
        }
        host.set_block_property(at, "open", flag(open));
        if open {
            host.set_block_property(at, "visible", "false");
        }
    }
}

/// The other leaf of a double door, whatever either does.
fn other_leaf(host: &dyn Host, pos: Pos, state: &State) -> Option<(Pos, State)> {
    let at = double_door_pos(pos, state)?;
    let other = door_at(host, at)?;
    let mut apart = state.clone();
    apart.set("open", flag(!other.flag("open")));
    is_double_door(&apart, &other).then_some((at, other))
}

fn sound(host: &mut dyn Host, pos: Pos, event: &str, volume: f32, pitch: f32) {
    host.play_sound(event, util::centre(pos), BLOCKS, volume, pitch);
}

/// `playSound(entity, level, pos, isOpening)`.
fn click_sound(host: &mut dyn Host, pos: Pos, open: bool) {
    let event = if open { "minecraft:block.iron_door.open" } else { "minecraft:block.iron_door.close" };
    sound(host, pos, event, 1.0, util::random_unit() * 0.1 + 0.9);
}

/// `SlidingDoorBlock.setOpen`: opens or shuts the door at `pos` and the other leaf of a double door. False if it is no
/// sliding door or already so.
pub(super) fn set_open(host: &mut dyn Host, pos: Pos, open: bool) -> bool {
    let Some(state) = door_at(&*host, pos) else { return false };
    if state.flag("open") == open {
        return false;
    }
    let other = other_leaf(&*host, pos, &state).filter(|(_, other)| other.flag("open") != open);
    set_leaf(host, pos, &state, open);
    if let Some((at, other)) = other {
        set_leaf(host, at, &other, open);
        click_sound(host, at, open);
    }
    click_sound(host, pos, open);
    true
}

impl Hooks for Doors {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for door in ["andesite_door", "copper_door"] {
            event.models.extend([fold_model(door, true), fold_model(door, false)]);
        }
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        is_sliding_door(event.block).then(|| (event.block.to_owned(), Compound::new()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if is_sliding_door(event.block) {
            event.ticks = true;
        }
    }

    /// `SlidingDoorBlockEntity.tick`, and what `neighborChanged` does for a double door.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if !is_sliding_door(&event.entity.id) {
            return;
        }
        let pos = event.pos;
        let Some(state) = door_at(&*host, pos).filter(|state| !upper(state)) else { return };
        let mut open = state.flag("open");

        let own = state.flag("powered");
        let either = own || other_leaf(&*host, pos, &state).is_some_and(|(_, other)| other.flag("powered"));
        let bits = i8::from(own) | i8::from(either) << 1;
        let last = match event.entity.nbt.get(&POWER.into()) {
            Some(Tag::Byte(bits)) => Some(*bits),
            _ => None,
        };
        if let Some(wanted) = rules::follow(last.map(|b| Power { own: b & 1 != 0, either: b & 2 != 0 }), Power { own, either }, open) {
            set_leaf(host, pos, &state, wanted);
            open = wanted;
        }
        if last != Some(bits) {
            event.entity.nbt.insert(POWER.into(), Tag::Byte(bits));
        }

        let visible = host.block_property(pos, "visible").as_deref() == Some("true");
        let value = util::float(&event.entity.nbt, VALUE).unwrap_or(0.0);
        let step = rules::tick(value, open, visible);
        if step.value != value {
            util::set_float(&mut event.entity.nbt, VALUE, step.value);
        }
        if let Some(visible) = step.visible {
            for at in [pos, util::add(pos, [0, 1, 0])] {
                if host.block(at) == state.name {
                    host.set_block_property(at, "visible", flag(visible));
                }
            }
        }
        if step.thud {
            sound(host, pos, "minecraft:block.iron_door.close", rules::SHUT_VOLUME, 1.0);
        }
    }

    /// `SlidingDoorBlock.useWithoutItem`.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        let Some(state) = door_at(&*host, pos) else { return Flow::Continue };
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if player.game_mode == util::SPECTATOR || player.sneaking && !hands_empty(&*host) {
            return Flow::Continue;
        }
        if !util::first_click(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        let open = !state.flag("open");
        let other = other_leaf(&*host, pos, &state).filter(|(_, other)| other.flag("open") != open);
        set_leaf(host, pos, &state, open);
        // One sound for a pair, and none for shutting: that comes with the thud.
        let mut last = pos;
        if let Some((at, other)) = other {
            set_leaf(host, at, &other, open);
            last = at;
        }
        if open {
            click_sound(host, last, true);
        }
        Flow::Cancel
    }

    /// `createRenderBoundingBox().inflate(1)`.
    fn block_entity_render_bounding_box(&self, _: &dyn Host, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if is_sliding_door(event.block) {
            for i in 0..3 {
                event.bounds[i] = event.bounds[i].min(-1.0);
                event.bounds[i + 3] = event.bounds[i + 3].max(if i == 1 { 3.0 } else { 2.0 });
            }
        }
    }

    /// `SlidingDoorRenderer`.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if !is_sliding_door(event.block) {
            return;
        }
        let property = |key: &str| host.block_state_property(event.state, key).unwrap_or_default().to_owned();
        if property("half") == "upper" {
            return;
        }
        let (open, visible) = (property("open") == "true", property("visible") == "true");
        let mut state = State::new(event.block);
        for key in ["facing", "hinge"] {
            state.set(key, &property(key));
        }
        let draw = &mut *event.draw;
        let value = if draw.in_scene {
            open.then_some(1.0)
        } else {
            look((None, event.pos), open, visible, draw)
        };
        let Some(value) = value else { return };
        for half in ["lower", "upper"] {
            state.set("half", half);
            draw.push();
            if half == "upper" {
                draw.translate([0.0, 1.0, 0.0]);
            }
            draw_half(host, draw, &state, value);
            draw.pop();
        }
    }
}

// --- drawing ------------------------------------------------------------------------------------------------------------------------

/// The doors a client sees: which structure they are on, if any, and where.
type Seen = HashMap<(Option<Pos>, Pos), Leaf>;

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// How far the door is, or `None` while its block's own model shows.
fn look(key: (Option<Pos>, Pos), open: bool, visible: bool, draw: &BlockEntityDraw) -> Option<f32> {
    let now = draw.game_time as f64 + f64::from(draw.partial);
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let seen = seen.get_or_insert_with(HashMap::new);
    if seen.len() > 1024 {
        seen.retain(|_, leaf| now - leaf.last_seen() < 200.0);
    }
    seen.entry(key).or_insert_with(|| Leaf::new(open, now)).look(open, visible, now)
}

fn fold_model(door: &str, left: bool) -> String {
    format!("create:block/{door}/{}", if left { "fold_left" } else { "fold_right" })
}

/// One half of a door from its block's corner. A folding door's two leaves are as high as the door: the lower half draws them.
fn draw_half(host: &dyn Host, draw: &mut BlockEntityDraw, state: &State, value: f32) {
    let facing = state.dir("facing").unwrap_or(Dir::North);
    let right = state.get("hinge") == Some("right");
    if rules::folds(&state.name) {
        if upper(state) {
            return;
        }
        for (left, ops) in rules::fold(facing, right, value) {
            draw.push();
            for op in ops {
                match op {
                    Op::Move(by) => draw.translate(by),
                    Op::TurnY(degrees) => draw.rotate_about([0.0, 1.0, 0.0], degrees, [0.0; 3]),
                }
            }
            host.draw_model(draw, &fold_model(state.path(), left), 0xFF_FFFF);
            draw.pop();
        }
        return;
    }
    let mut by = rules::slide(facing, right, value);
    if upper(state) {
        by[1] -= rules::DOWN;
    }
    draw.push();
    draw.translate(by);
    shut_model(host, draw, state);
    draw.pop();
}

/// The model of a shut door.
fn shut_model(host: &dyn Host, draw: &mut BlockEntityDraw, state: &State) {
    let of = |key: &'static str| (key, state.get(key).unwrap_or_default());
    let props = [of("facing"), of("half"), of("hinge"), ("open", "false"), ("powered", "false"), ("visible", "true")];
    host.draw_block(draw, &state.name, &props);
}

thread_local! {
    /// The structure being drawn, for doors that move, and the block of it.
    static ON: Cell<Option<(Pos, Pos)>> = const { Cell::new(None) };
}

/// The block at `local` of the structure known as `owner` is drawn next (`None`: its doors don't move).
pub(super) fn on_structure(owner: Option<Pos>, local: Pos) {
    ON.with(|on| on.set(owner.map(|owner| (owner, local))));
}

/// The structure is drawn.
pub(super) fn off_structure() {
    ON.with(|on| on.set(None));
}

/// A door of a structure, whose chunk model is empty while it is open. False for any other block.
pub(super) fn draw_carried(host: &dyn Host, draw: &mut BlockEntityDraw, state: &State) -> bool {
    if !is_sliding_door(&state.name) {
        return false;
    }
    let open = state.flag("open");
    let value = match ON.with(Cell::get) {
        Some((owner, local)) => look((Some(owner), local), open, true, draw),
        None => open.then_some(1.0),
    };
    match value {
        Some(value) => draw_half(host, draw, state, value),
        None => shut_model(host, draw, state),
    }
    true
}
