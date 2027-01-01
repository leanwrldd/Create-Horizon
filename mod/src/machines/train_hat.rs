//! The hats of Create's staff (`CreateHatArmorLayer`, `EntityHats.getHatFor`), on a head that wears nothing else. The Train Hat is a
//! seated conductor's: `schedule_hand::wears_train_hat` (a rider of a seat in front of Train Controls, on a carriage with a schedule; a
//! player's carriage needs none). The stock keeper's is that of the rider of a Seat beside one Stock Ticker
//! (`stock_screen::ticker_of_keeper`). Where a hat sits on a head is `rules::trains::train_hat`.
//!
//! - **Drawing on a mob**: Horizon's entity layers (`register_entity_layers`, `EntityRenderLayer::submit`) draw over a living
//!   entity of a type, in its own frame, after its model; humanoid models also hand over their head's pose (`PosedParts`). A layer
//!   has no host and the game's riders of a carriage are this mod's seat markers (which the client doesn't see), so the server tells
//!   each player which entities wear which hat (`create:train_hats`, from `player_tick`) and the layer looks the frame's entity up
//!   in that list. The models are `create:entity/train_hat` and `create:entity/logistics_hat`, resolved with the other standalone ones.
//! - **What is covered**: the zombie family, the skeletons, villagers, the wandering trader and the illagers, and players
//!   (`rules::trains::train_hat::TARGETS`), each with a head written down. Every type in Create's `train_hat_info` data
//!   (`rules::trains::train_hat_info::INFO`) too: a layer can't read the renderer's model as Create's does, so `client_setup` bakes the
//!   type's vanilla layer (`bake_layer("minecraft:cow#main")`, and `cow_baby#main` for a baby), turns it into the tree the rules
//!   walk (`ModelNode`) and keeps the head's mount; the layer looks its type up. Types whose layer has no head by that path
//!   (pufferfish and tropical fish have a model per variant) get no hat. Piglins take Horizon's own head pose, the rest turn the
//!   head's part with the entity's head angles. A baby's own model carries its size, so only the entity's `scale` is applied.
//! - **The Blaze Burner's hat** (`BlazeBurnerRenderer.renderShared`) is drawn by `burner::draw_head` on a carriage's conducting burner
//!   (`train_draw.rs` reads the `Hats` list `trains.rs` writes into the anchor, from `carriage_contraption::hat_burners`). The head turns
//!   along the carriage's motion while it moves (`BlazeBurnerMovementBehaviour.getTargetAngle`, `rules::burner_head`) and to the camera
//!   otherwise; goggles on the burner are drawn too.
//! - `TrainHat` in a mob's persistent data isn't read.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use create_kinetics::rules::trains::train_hat::{self as rules, Hat, HeadPose, HeadSource, Mount, Op};
use crate::compat::{Hooks, Host, NetFromServerEvent, PlayerTickEvent, StandaloneModelsEvent};

use create_kinetics::rules::trains::train_hat_info as info;

use super::{seat, stock_screen, trains};
use crate::util;

pub const CHANNEL: &str = "create:train_hats";
/// How often the server works out who wears the hat (ticks), and how often it repeats an unchanged list.
const EVERY: i64 = 10;
const REPEAT: i64 = 200;

struct Hats;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Hats)
}

/// The entities that wear a hat, as the client last heard.
static WEARERS: LazyLock<Mutex<HashMap<u32, Hat>>> = LazyLock::new(Mutex::default);
/// What a player was last told, and when.
type Told = (Vec<(u32, Hat)>, i64);
static SENT: LazyLock<Mutex<HashMap<u128, Told>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// --- the heads of the types Create has data for ------------------------------------------------------------------------------------

/// What `client_setup` read of a type's model: the head of the adult and, where the game has one, the baby.
#[derive(Default)]
struct Baked {
    adult: Option<info::ModelMount>,
    baby: Option<info::ModelMount>,
}

static BAKED: LazyLock<Mutex<HashMap<String, Baked>>> = LazyLock::new(Mutex::default);

/// A baked part as the rules' tree: its pose now (as baked), the boxes its faces make and its children.
fn node_of(name: &str, part: &mod_api::ModelPart) -> info::ModelNode {
    let faces: Vec<[[f32; 3]; 4]> = part.polygons.iter().map(|p| p.vertices.map(|v| v.pos)).collect();
    info::ModelNode {
        name: name.to_owned(),
        pose: [part.x, part.y, part.z, part.x_rot, part.y_rot, part.z_rot, part.x_scale, part.y_scale, part.z_scale],
        cubes: info::cubes_of(&faces),
        children: part.children().map(|(n, c)| node_of(n, c)).collect(),
    }
}

fn mount_of(host: &dyn mod_api::ClientHost, layer: &str, entity_type: &str) -> Option<info::ModelMount> {
    let root = node_of("root", &host.bake_layer(layer)?);
    info::resolve(&root, entity_type, &info::info_for(entity_type))
}

/// `FMLClientSetupEvent`: the vanilla layers are baked and the heads found, once.
pub(crate) fn client_setup(host: &mut dyn mod_api::ClientHost) {
    let mut table = lock(&BAKED);
    for entity_type in info::types() {
        let adult = mount_of(&*host, &format!("{entity_type}#main"), entity_type);
        let baby = mount_of(&*host, &format!("{entity_type}_baby#main"), entity_type);
        table.insert(entity_type.to_owned(), Baked { adult, baby });
    }
}

/// The hat of the entity drawn: the server's list says, or it is a Ponder scene's conductor birb
/// (`conductorBirb`), which has no id the list could name and is marked by its scale instead
/// (`rules::ponder_entities::CONDUCTOR_SCALE`).
fn worn_by(entity: &mod_api::EntityRenderState) -> Option<Hat> {
    let birb = || entity.living.is_some_and(|living| create_kinetics::rules::ponder_entities::is_conductor_scale(living.scale));
    lock(&WEARERS).get(&entity.id).copied().or_else(|| birb().then_some(Hat::Train))
}

/// The layer of a type whose head is in the table: `CreateHatArmorLayer` with `TrainHatInfo`.
struct ModelLayer {
    entity_type: String,
}

impl mod_api::EntityRenderLayer for ModelLayer {
    fn submit(
        &self,
        entity: &mod_api::EntityRenderState,
        parts: Option<&mod_api::PosedParts>,
        draw: &mut dyn mod_api::BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(hat) = worn_by(entity) else { return Ok(()) };
        let Some(model) = crate::compat::adapter::model(hat.model()) else { return Ok(()) };
        let living = entity.living;
        let baby = living.is_some_and(|l| l.is_baby);
        let (mount, scale) = {
            let table = lock(&BAKED);
            let Some(baked) = table.get(&self.entity_type) else { return Ok(()) };
            let scale = living.map_or(1.0, |l| l.scale);
            match (&baked.baby, baby) {
                (Some(own), true) => (own.clone(), scale),
                _ => {
                    let Some(adult) = baked.adult.clone() else { return Ok(()) };
                    (adult, if baby { scale * living.map_or(1.0, |l| l.age_scale) } else { scale })
                }
            }
        };
        let head = living.map_or([0.0; 2], |l| [f64::from(l.x_rot).to_radians(), f64::from(l.y_rot).to_radians()]);
        let posed = parts.and_then(|p| p.get(mod_api::HumanoidPart::Head)).map(|part| HeadPose {
            position: [f64::from(part.pose.x), f64::from(part.pose.y), f64::from(part.pose.z)],
            angles: [f64::from(part.pose.x_rot), f64::from(part.pose.y_rot), f64::from(part.pose.z_rot)],
        });
        draw.push();
        for op in info::mount_ops(&mount, head, posed.as_ref(), scale) {
            match op {
                Op::Translate(v) => draw.translate(v.map(|x| x as f32)),
                Op::Scale(v) => draw.scale(v.map(|x| x as f32)),
                Op::Rotate(axis, degrees) => draw.rotate_about(axis, degrees, [0.0; 3]),
            }
        }
        let drawn = draw.model(model, rules::TINT);
        draw.pop();
        drawn.map_err(|e| format!("train hat: {e:?}"))
    }
}

// --- the layer ---------------------------------------------------------------------------------------------------------------------

struct HatLayer {
    mount: Mount,
}

impl mod_api::EntityRenderLayer for HatLayer {
    fn submit(
        &self,
        entity: &mod_api::EntityRenderState,
        parts: Option<&mod_api::PosedParts>,
        draw: &mut dyn mod_api::BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(hat) = worn_by(entity) else { return Ok(()) };
        let Some(model) = crate::compat::adapter::model(hat.model()) else { return Ok(()) };
        let head = match self.mount.source {
            HeadSource::Posed => {
                let Some(part) = parts.and_then(|p| p.get(mod_api::HumanoidPart::Head)) else { return Ok(()) };
                if !part.visible {
                    return Ok(());
                }
                let pose = part.pose;
                HeadPose {
                    position: [f64::from(pose.x), f64::from(pose.y), f64::from(pose.z)],
                    angles: [f64::from(pose.x_rot), f64::from(pose.y_rot), f64::from(pose.z_rot)],
                }
            }
            HeadSource::Free => {
                let (yaw, pitch) = entity.living.map_or((0.0, 0.0), |l| (l.y_rot, l.x_rot));
                HeadPose { position: [0.0; 3], angles: [f64::from(pitch).to_radians(), f64::from(yaw).to_radians(), 0.0] }
            }
        };
        let size = entity.living.map_or(1.0, |l| l.scale * l.age_scale);
        draw.push();
        for op in rules::hat_ops(&self.mount, &head, size) {
            match op {
                Op::Translate(v) => draw.translate(v.map(|x| x as f32)),
                Op::Scale(v) => draw.scale(v.map(|x| x as f32)),
                Op::Rotate(axis, degrees) => draw.rotate_about(axis, degrees, [0.0; 3]),
            }
        }
        let drawn = draw.model(model, rules::TINT);
        draw.pop();
        drawn.map_err(|e| format!("train hat: {e:?}"))
    }
}

/// `CreateHatArmorLayer.registerOnAll`: the layer on every type that has a known head, and on both player models.
pub(crate) fn register_entity_layers(event: &mut mod_api::RegisterEntityLayersEvent<'_>) {
    for target in rules::TARGETS {
        let Some(mount) = rules::mount_for(target) else { continue };
        let _ = event.layers.add(mod_api::LayerTarget::Entity((*target).to_owned()), Arc::new(HatLayer { mount }));
    }
    for entity_type in info::types().filter(|t| !rules::TARGETS.contains(t)) {
        let layer = Arc::new(ModelLayer { entity_type: entity_type.to_owned() });
        let _ = event.layers.add(mod_api::LayerTarget::Entity(entity_type.to_owned()), layer);
    }
    for model in [mod_api::PlayerModel::Wide, mod_api::PlayerModel::Slim] {
        let _ = event.layers.add(mod_api::LayerTarget::Player(model), Arc::new(HatLayer { mount: rules::PLAYER }));
    }
}

// --- who wears it --------------------------------------------------------------------------------------------------------------------

/// `getHatFor` of everyone seated in the level.
fn wearers(host: &mut dyn Host) -> Vec<(u32, Hat)> {
    let dimension = host.dimension().to_owned();
    let mut out: Vec<(u32, Hat)> = trains::hat_wearers(&*host, &dimension).into_iter().map(|id| (id, Hat::Train)).collect();
    for id in seat::sitting(&*host, &dimension) {
        if stock_screen::ticker_of_keeper(host, id).is_some() {
            out.push((id, Hat::Logistics));
        }
    }
    out.retain(|(id, _)| bare_headed(&*host, *id));
    out.sort_unstable();
    out
}

/// `entity.getItemBySlot(EquipmentSlot.HEAD).isEmpty()`.
fn bare_headed(host: &dyn Host, id: u32) -> bool {
    let head = host.entity(id).and_then(|entity| host.living(entity)).and_then(|living| {
        living.equipment(host.new_host(), mod_api::EquipmentSlot::Head)
    });
    head.is_none()
}

impl Hooks for Hats {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.push(rules::LOGISTICS_MODEL.to_owned());
    }

    /// The server tells the player who wears a hat in the player's dimension.
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let now = util::game_time(&*host);
        if now % EVERY != 0 {
            return;
        }
        let Some(player) = host.acting_player() else { return };
        let ids = wearers(host);
        let fresh = {
            let sent = lock(&SENT);
            match sent.get(&player.uuid) {
                Some((last, at)) => *last != ids || now - *at >= REPEAT || now < *at,
                None => !ids.is_empty(),
            }
        };
        if fresh && host.net_send_to_player(player.uuid, CHANNEL, &rules::encode_wearers(&ids)).is_ok() {
            lock(&SENT).insert(player.uuid, (ids, now));
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == CHANNEL
            && let Some(ids) = rules::decode_wearers(event.data)
        {
            *lock(&WEARERS) = ids.into_iter().collect();
        }
    }
}
