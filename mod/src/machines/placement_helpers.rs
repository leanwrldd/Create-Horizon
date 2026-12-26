//! The placement helpers of every block but the shafts and cogwheels (those are `cog_placement.rs`): a Drill clicked with a
//! Drill puts the next one beside it, a Gantry Shaft goes on at the end of its line, and so on; and the Roller that goes one
//! up over a full floor (`RollerBlockItem`). Every rule is in `create_kinetics::rules::placement_helpers`.
//!
//! - **Server**, on the click: the block is placed with its sound and one item taken (`cog_placement::place_for`).
//! - **Client**, on the same click: the same decision, so the game doesn't predict a block at the face clicked.
//! - The spot is shown by `cog_placement.rs`, which asks [`ghost`] for what isn't a shaft's or a cogwheel's.
//!
//! The Metal Girder and the Steam Engine place in their own modules (`girder.rs`, `steam_engine.rs`).

use create_kinetics::rules::cog_placement::Click;
use create_kinetics::rules::contraption::State;
use create_kinetics::rules::placement_helpers::{self as rules, Answer, World};
use create_kinetics::rules::standing::is_face_full;
use create_kinetics::{Dir, Pos};

use mod_api::{HostBlockStates, SupportType};

use super::cog_placement::{Reader, click_of, place_for};
use crate::compat::Hooks;
use crate::compat::adapter::Adapter;

/// The module list wants a `Hooks` of every file; these hooks are called from `lib.rs` and `parts.rs`.
struct Shared;
impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

const ROLLER: &str = "create:mechanical_roller";

impl World for Reader<'_> {
    fn state(&self, pos: Pos) -> Option<State> {
        let state = self.level.block_state(self.host, pos)?;
        self.host.block_state_string(state).map(|text| State::parse(&text))
    }
    fn sturdy(&self, pos: Pos, face: Dir) -> bool {
        self.level.block_face_sturdy(self.host, pos, super::standing::face_of(face), SupportType::Full).unwrap_or(false)
    }
}

/// `[yaw, pitch]` of the player's entity.
fn look(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> [f32; 2] {
    entity.rotation(host).unwrap_or_default()
}

fn decide(host: &dyn mod_api::Host, click: &mod_api::BlockClick<'_>, sneaking: bool, entity: mod_api::EntityRef) -> Option<Answer> {
    let item = click.stack?.item().id(host).to_string();
    let reader = Reader::new(host)?;
    let at = click_of(host, click.pos, &click.hit, sneaking, Some(entity))?;
    let answer = rules::on_click(&item, &at, look(host, entity)[1], &reader);
    if answer == Answer::Pass {
        return None;
    }
    // A value box under the crosshair is asked first (`ValueSettingsInputHandler`).
    let block = reader.state(click.pos)?.name;
    let boxed = super::value_box::box_at(&Adapter::Base(host), click.pos, &block, click.hit.point, click.hit.face, false);
    (!boxed).then_some(answer)
}

/// `right_click_block` on either side; consumed with `Success` when a helper answers.
pub(crate) fn right_click_block(
    host: &mut mod_api::HostSide<'_>,
    event: &mut mod_api::RightClickBlockEvent<'_>,
) -> mod_api::Flow {
    let click = event.click;
    let answer = match host {
        mod_api::HostSide::Client(host) => {
            let host: &dyn mod_api::ClientHost = &**host;
            host.camera_entity().and_then(|entity| {
                decide(host, click, entity.is_shift_key_down(host).unwrap_or(false), entity)
            })
        }
        mod_api::HostSide::Server(host) => {
            let Some(player) = host.player(click.player) else { return mod_api::Flow::Continue };
            // `player.mayBuild()`.
            if matches!(player.game_mode(&**host), Some(mod_api::GameMode::Adventure | mod_api::GameMode::Spectator)) {
                return mod_api::Flow::Continue;
            }
            let sneaking = player.is_secondary_use_active(&**host).unwrap_or(false);
            let answer = decide(&**host, click, sneaking, player.entity());
            if let (Some(Answer::Place(pos, state)), Some(stack)) = (&answer, click.stack)
                && let Some(state) = host.block_state_id(&state.text())
            {
                place_for(&mut **host, click.hand, stack, player, *pos, state);
            }
            answer
        }
    };
    if answer.is_none() {
        return mod_api::Flow::Continue;
    }
    *event.cancellation_result = mod_api::InteractionResult::Success;
    mod_api::Flow::Cancel
}

/// Where the held `item` would go for the block looked at, and the boxes to show there.
pub(super) fn ghost(host: &dyn mod_api::Host, item: &str, at: &Click, entity: mod_api::EntityRef) -> Option<(Pos, Vec<[f64; 6]>)> {
    let reader = Reader::new(host)?;
    let [yaw, pitch] = look(host, entity);
    let (pos, state) = rules::ghost(item, at, yaw, pitch, &reader)?;
    Some((pos, rules::ghost_boxes(&state)))
}

/// `Block.isFaceFull(state.getCollisionShape(level, pos), Direction.UP)`.
fn full_floor(host: &dyn mod_api::Host, level: mod_api::LevelRef, pos: Pos) -> bool {
    let low = pos.map(f64::from);
    let cell = [low[0], low[1], low[2], low[0] + 1.0, low[1] + 1.0, low[2] + 1.0];
    let boxes = level.collision_boxes(host, cell).unwrap_or_default();
    // World boxes; a neighbour's that only touches the cell covers none of it.
    let local: Vec<[f64; 6]> = boxes.iter().map(|b| std::array::from_fn(|i| (b[i] - low[i % 3]).clamp(0.0, 1.0))).collect();
    is_face_full(&local, Dir::Up)
}

/// Where a Roller used on this block goes when it isn't where it was clicked; `Some(None)` where it can't.
fn raised(host: &dyn mod_api::Host, event: &mod_api::UseOnEvent<'_>) -> Option<Option<Pos>> {
    if event.stack.item().id(host) != ROLLER {
        return None;
    }
    let level = host.level(host.dimension())?;
    let free = |pos: Pos| {
        level.block_state(host, pos).is_some_and(|state| host.block_states().replaceable(state).unwrap_or(false))
    };
    let face = Dir::from_normal(event.face)?;
    let n = face.normal();
    let beside = |pos: Pos| std::array::from_fn(|i| pos[i] + n[i]);
    let spot = if free(event.pos) { event.pos } else { beside(event.pos) };
    rules::raised(spot, face, full_floor(host, level, [spot[0], spot[1] - 1, spot[2]]), &free)
}

/// `RollerBlockItem.place`, from `ItemPart::use_on` on either side. `None`: the ordinary placement.
pub(crate) fn use_on(host: &mut mod_api::HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<mod_api::InteractionResult> {
    use mod_api::InteractionResult::{Fail, Success};
    let host = match host {
        mod_api::HostSide::Client(host) => {
            return raised(&**host, event).map(|at| if at.is_some() { Success } else { Fail });
        }
        mod_api::HostSide::Server(host) => &mut **host,
    };
    let Some(at) = raised(&*host, event)? else { return Some(Fail) };
    let player = host.player(event.player)?;
    if matches!(player.game_mode(&*host), Some(mod_api::GameMode::Adventure | mod_api::GameMode::Spectator)) {
        return Some(Fail);
    }
    // `RollerBlock.getStateForPlacement`.
    let facing = create_kinetics::looking(look(&*host, player.entity())[0], 0.0).opposite();
    let state = host.block_state_id(&State::new(ROLLER).with("facing", facing.name()).text())?;
    let level = host.level(host.dimension())?;
    if level.is_unobstructed(&*host, at, state) == Ok(false) || !place_for(host, event.hand, event.stack, player, at, state) {
        return Some(Fail);
    }
    Some(Success)
}
