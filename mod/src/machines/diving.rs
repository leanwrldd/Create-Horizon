//! The Copper and Netherite Diving Helmets and Boots (`DivingHelmetItem`, `DivingBootsItem`,
//! `NetheriteDivingHandler`): the helmet lets a player breathe under water on the air of a worn
//! backtank; a netherite helmet also drains a netherite tank in lava, and a full netherite set (helmet,
//! netherite backtank with air, leggings, boots) makes the player immune to fire and lava; the boots
//! pull a player down in water, let them jump off the sea floor and walk faster there, and the
//! netherite ones walk through lava. The air left is shown above the hotbar (`RemainingAirOverlay`). The
//! rules are `create_kinetics::rules::diving`; this is the glue.
//!
//! Known differences from Create, for the README:
//! - No Aqua Affinity from the helmet (`DivingHelmetItem.supportsEnchantment`): it can't be faked without an
//!   enchantment of its own.
//! - Horizon's `living_breathe` hook has no host, so the player's gear is read in their own tick and
//!   the hook answers from what was read (one tick old). The tank's air is taken a second later in
//!   the level tick, because a player's slots can't be changed inside their own hook.
//! - Fire immunity (`setFireImmune`) is the cancelling of fire, lava and hot-floor damage for a player in the full set, who is
//!   put out every tick and sees no flames. In third person they still show for a moment.
//! - The boots' pull in water and the netherite boots' speed in lava are given after the player's own tick, not
//!   inside their move (`LavaSwimmingMixin`): the numbers come out the same except for the game's own hop out of
//!   lava against a wall, which they speed up too.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use create_kinetics::rules::backtank as tank;
use create_kinetics::rules::diving::{self as rules, Breath};
use crate::compat::{
    Adapter, ClientTickPostEvent, EquipmentSlot, Flow, Hooks, Host, HudEvent, ItemStack, LevelTickPostEvent, MovementInputEvent,
    LivingBreatheEvent, LivingIncomingDamageV3Event, NativeInventoryKind, PlayerTickEvent, Tag, Text, TextExt,
};

use super::backtank::{air_of, max_of};
use crate::util;

/// The chest slot in `NativeInventoryKind::Player`'s numbering (36 feet, 37 legs, 38 chest, 39 head).
const CHEST: usize = 38;

/// `ChatFormatting.RED`, `GOLD` and `GRAY`.
const RED: u32 = 0xFF_5555;
const GOLD: u32 = 0xFF_AA00;
const GRAY: u32 = 0xAA_AAAA;

struct Diving;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Diving)
}

/// What a player wore at their last tick.
#[derive(Clone, Default)]
struct Worn {
    entity_id: u32,
    helmet: Option<String>,
    /// The worn chest item and its air.
    chest: Option<(String, i32)>,
    chest_stack: Option<ItemStack>,
    legs: Option<String>,
    feet: Option<String>,
    in_lava: bool,
    full_set: bool,
    /// The helmet gave a breath in water since their last tick.
    breathed: bool,
    seen: i64,
    /// Ticks the helmet has been breathing for them, and ticks in lava.
    breathing: u32,
    lava: u32,
    /// Air to take from the chest tank in the next level tick.
    owed: i32,
    dimension: &'static str,
    /// Where the player stood at their last tick: the warnings' sounds play there.
    position: [f64; 3],
}

/// One use of an air-using tool.
struct Use {
    player: u128,
    item: &'static str,
    slot: EquipmentSlot,
    cost: i32,
}

/// Uses since each player's last tick.
static USES: Mutex<Vec<Use>> = Mutex::new(Vec::new());

/// `if (!BacktankUtil.canAbsorbDamage(player, uses)) stack.hurtAndBreak(1, player, slot)` at the player's next tick: a worn tank
/// pays `cost` air, else the `item` in `slot` wears.
pub(super) fn use_tool(player: u128, item: &'static str, slot: EquipmentSlot, cost: i32) {
    USES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Use { player, item, slot, cost });
}

fn settle_uses(host: &mut dyn Host, uuid: u128, creative: bool) {
    let mine: Vec<Use> = {
        let mut uses = USES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if uses.is_empty() {
            return;
        }
        uses.extract_if(.., |one| one.player == uuid).collect()
    };
    for one in mine {
        if creative || owe_air(uuid, one.cost) || !id_of(host, uuid, one.slot).is_some_and(|stack| &*stack.item == one.item) {
            continue;
        }
        let server = host.new_server();
        if let Some(living) = server.player(uuid).and_then(|player| server.living(player.entity())) {
            living.hurt_and_break(server, one.slot, 1);
        }
    }
}

/// `BacktankUtil.getBarWidth` and `getBarColor` of an air-using tool: those of the worn tank, while it has air.
pub(super) fn tank_bar(host: &dyn Host) -> Option<(i32, u32)> {
    let chest = host.equipment(EquipmentSlot::Chest).filter(|stack| tank::is_backtank(&stack.item))?;
    let air = air_of(&chest);
    (air > 0).then(|| (tank::bar_width(air, max_of(&chest)), tank::BAR_COLOR))
}

static WORN: Mutex<BTreeMap<u128, Worn>> = Mutex::new(BTreeMap::new());

fn worn() -> std::sync::MutexGuard<'static, BTreeMap<u128, Worn>> {
    WORN.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn id_of(host: &dyn Host, uuid: u128, slot: EquipmentSlot) -> Option<ItemStack> {
    host.player_equipment(uuid, slot)
}

/// `BacktankUtil.canAbsorbDamage` for another module (the Extendo Grip): the worn tank pays `n` air if
/// it has any, and the answer says whether it did.
pub(crate) fn owe_air(uuid: u128, n: i32) -> bool {
    let mut all = worn();
    let Some(entry) = all.get_mut(&uuid) else {
        return false;
    };
    let has_air = entry.chest.as_ref().is_some_and(|(id, air)| tank::is_backtank(id) && *air - entry.owed > 0);
    if has_air {
        entry.owed += n;
    }
    has_air
}

impl Hooks for Diving {
    /// Reads the player's gear and what it asks for.
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else {
            return;
        };
        let uuid = player.uuid;
        settle_uses(host, uuid, player.game_mode == util::CREATIVE);
        let helmet = id_of(&*host, uuid, EquipmentSlot::Head);
        let chest = id_of(&*host, uuid, EquipmentSlot::Chest);
        let legs = id_of(&*host, uuid, EquipmentSlot::Legs);
        let feet = id_of(&*host, uuid, EquipmentSlot::Feet);
        let helmet_id = helmet.as_ref().map(|s| s.item.to_string());
        let chest_air = chest.as_ref().map(|s| (s.item.to_string(), if tank::is_backtank(&s.item) { air_of(s) } else { 0 }));
        let legs_id = legs.as_ref().map(|s| s.item.to_string());
        let feet_id = feet.as_ref().map(|s| s.item.to_string());
        let relevant = helmet_id.as_deref().is_some_and(rules::is_diving_helmet)
            || chest_air.as_ref().is_some_and(|(id, _)| tank::is_backtank(id));
        if !relevant {
            worn().remove(&uuid);
            return;
        }
        let eye = [
            player.position[0].floor() as i32,
            (player.position[1] + f64::from(player.eye_height)).floor() as i32,
            player.position[2].floor() as i32,
        ];
        let feet_pos = [eye[0], player.position[1].floor() as i32, eye[2]];
        let in_lava = host.block(eye) == "minecraft:lava" || host.block(feet_pos) == "minecraft:lava";
        let chest_ref = chest_air.as_ref().map(|(id, air)| (id.as_str(), *air));
        let full_set = rules::full_netherite_set(helmet_id.as_deref(), chest_ref, legs_id.as_deref(), feet_id.as_deref());
        let now = util::game_time(&*host);
        let dimension = host.dimension();
        let mut all = worn();
        let entry = all.entry(uuid).or_default();
        entry.entity_id = player.entity_id as u32;
        entry.helmet = helmet_id;
        entry.chest = chest_air;
        entry.chest_stack = chest;
        entry.legs = legs_id;
        entry.feet = feet_id;
        entry.in_lava = in_lava;
        entry.full_set = full_set;
        entry.seen = now;
        entry.dimension = dimension;
        entry.position = player.position;
        if std::mem::take(&mut entry.breathed) {
            super::advancements::award_player(host, uuid, create_kinetics::rules::advancements::DIVING_SUIT);
        }
        let has_air = entry.chest.as_ref().is_some_and(|(_, air)| *air > 0);
        if in_lava && has_air && entry.helmet.as_deref() == Some(rules::NETHERITE_HELMET) {
            super::advancements::award_player(host, uuid, create_kinetics::rules::advancements::DIVING_SUIT_LAVA);
        }
        // `breatheUnderwater` in lava: a netherite helmet and tank give a second of air for a second.
        if in_lava {
            entry.lava += 1;
            let chest_ref = entry.chest.as_ref().map(|(id, air)| (id.as_str(), *air));
            if rules::lava_drain(entry.helmet.as_deref(), chest_ref, true, entry.lava) {
                entry.owed += 1;
            }
        } else {
            entry.lava = 0;
        }
    }

    /// `DivingHelmetItem.breatheUnderwater` for water.
    fn living_breathe(&self, event: &mut LivingBreatheEvent<'_>) {
        if event.kind != "minecraft:player" {
            return;
        }
        let mut all = worn();
        let Some(entry) = all.values_mut().find(|w| w.entity_id == event.entity) else {
            return;
        };
        let helmet = entry.helmet.as_deref().is_some_and(rules::is_diving_helmet);
        let air = entry.chest.as_ref().map_or(0, |(_, air)| *air) - entry.owed;
        let Breath { can_breathe, refill, uses_air } = rules::breathe(event.can_breathe, helmet, air, entry.breathing);
        if refill.is_none() {
            entry.breathing = 0;
            return;
        }
        entry.breathing += 1;
        entry.breathed = true;
        event.can_breathe = can_breathe;
        if let Some(refill) = refill {
            event.refill = refill;
        }
        if uses_air {
            entry.owed += 1;
        }
    }

    /// `setFireImmune`: a fully dressed player takes no fire damage.
    fn living_incoming_damage_v3(&self, event: &mut LivingIncomingDamageV3Event<'_>) -> Flow {
        if !rules::is_fire_damage(event.damage_type) {
            return Flow::Continue;
        }
        let Some(uuid) = event.victim_uuid else {
            return Flow::Continue;
        };
        if worn().get(&uuid).is_some_and(|w| w.full_set) { Flow::Cancel } else { Flow::Continue }
    }

    /// `BacktankUtil.consumeAir`: the air a worn tank owes comes out of its stack, with the warnings.
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        let now = util::game_time(&*host);
        let jobs: Vec<(u128, i32, ItemStack, [f64; 3])> = worn()
            .iter()
            .filter(|(_, w)| w.owed > 0 && w.dimension == event.dimension && now - w.seen <= 3)
            .filter_map(|(uuid, w)| Some((*uuid, w.owed, w.chest_stack.clone()?, w.position)))
            .collect();
        for (uuid, owed, stack, position) in jobs {
            if !tank::is_backtank(&stack.item) {
                if let Some(w) = worn().get_mut(&uuid) {
                    w.owed = 0;
                }
                continue;
            }
            let max = max_of(&stack);
            let air = air_of(&stack);
            let new_air = tank::consume(air, max, owed);
            let mut new_stack = stack.clone();
            if host.set_component(&mut new_stack, tank::COMPONENT, Tag::Int(new_air)).is_err() {
                continue;
            }
            let done = host
                .set_inventory_slot_typed(uuid, NativeInventoryKind::Player, CHEST, Some(&stack), Some(new_stack.clone()))
                .is_ok();
            if !done {
                continue;
            }
            if let Some(w) = worn().get_mut(&uuid) {
                w.owed = 0;
                w.chest_stack = Some(new_stack);
                if let Some((_, a)) = &mut w.chest {
                    *a = new_air;
                }
            }
            for warning in tank::warnings(air, new_air, max) {
                let depleted = warning == tank::Warning::Depleted;
                let (key, line) = if depleted { ("create.backtank.depleted", "Backtank depleted") } else { ("create.backtank.low", "Backtank low on air") };
                let mark = Text::literal("\u{26A0} ".to_owned()).with_color(if depleted { RED } else { GOLD });
                let subtitle = mark.append(Text::translate_with_fallback(key, line, vec![]).with_color(GRAY));
                let server = host.new_server();
                if let Some(player) = server.player(uuid) {
                    player.title_times(server, 10, 40, 10);
                    let _ = player.subtitle(server, subtitle);
                    let _ = player.title(server, Text::literal(String::new()));
                }
                // `BacktankUtil.sendWarning`: `DENY.play(.., 1, 1.25f)` and `STEAM.play(.., .5f, .5f)` at the player's block.
                let at = position.map(|v| v.floor() + 0.5);
                util::create_sound(host, "deny", at, 1.0, 1.25);
                util::create_sound(host, "steam", at, 0.5, 0.5);
            }
        }
        // `setFireImmune`: the full set doesn't burn.
        let immune: Vec<u128> =
            worn().iter().filter(|(_, w)| w.full_set && w.dimension == event.dimension).map(|(uuid, _)| *uuid).collect();
        for uuid in immune {
            let server = host.new_server();
            if let Some(player) = server.player(uuid) {
                player.entity().clear_fire(server);
            }
        }
        // Forget players that stopped ticking.
        worn().retain(|_, w| now - w.seen <= 40);
    }

    /// The keys that move the player, for the boots.
    fn movement_input(&self, host: &dyn Host, event: &mut MovementInputEvent) {
        if host.window() {
            *KEYS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                Keys { forward: event.forward, strafe: event.strafe, jumping: event.jump, sneaking: event.sneak };
        }
    }

    /// `DivingBootsItem.accelerateDescentUnderwater` and `LavaSwimmingMixin`, on the client that moves the player.
    fn client_tick_post(&self, host: &mut dyn Host, _: &mut ClientTickPostEvent) {
        if !host.window() {
            return;
        }
        let Some(boots) = host.equipment(EquipmentSlot::Feet).filter(|boots| rules::is_diving_boots(&boots.item)) else {
            LAVA_GROUNDED.store(false, Ordering::Relaxed);
            return;
        };
        if let Some(kick) = boots_kick(&*host, &boots.item)
            && kick != [0.0; 3]
        {
            host.push_player(kick.map(|v| v as f32));
        }
    }

    /// `RemainingAirOverlay`.
    fn hud(&self, host: &mut dyn Host, event: &mut HudEvent<'_>) {
        if !host.client_state().is_some_and(|state| state.logged_in && !state.gui_hidden) {
            return;
        }
        let Some((tank_id, air)) = air_left(&*host) else { return };
        let (x, y) = rules::air_at([event.batch.width as i32, event.batch.height as i32], &tank_id);
        host.item(event.batch, &tank_id, [x as f32, y as f32], 16.0);
        host.text(event.batch, &rules::air_text(air), [(x + 16) as f32, (y + 5) as f32], rules::air_colour(air), true);
    }
}

// ---- the client ----------------------------------------------------------------------------------------------------

/// What the player held down at the last tick.
#[derive(Clone, Copy)]
struct Keys {
    forward: f32,
    strafe: f32,
    jumping: bool,
    sneaking: bool,
}

static KEYS: Mutex<Keys> = Mutex::new(Keys { forward: 0.0, strafe: 0.0, jumping: false, sneaking: false });
/// `LavaGrounded` in Create's persistent data: the player stood on the ground in lava at the last tick.
static LAVA_GROUNDED: AtomicBool = AtomicBool::new(false);

/// A player in the full netherite set can't burn (`setFireImmune`), so no flames stand before their eyes.
pub(crate) fn screen_effect(client: &dyn mod_api::ClientHost, event: &mut mod_api::ExtractBlockScreenEffectEvent) -> Flow {
    if event.effect != mod_api::BlockScreenEffect::Fire {
        return Flow::Continue;
    }
    let host = Adapter::Client(client);
    let worn = |slot| host.equipment(slot);
    let (helmet, chest) = (worn(EquipmentSlot::Head), worn(EquipmentSlot::Chest));
    let (legs, feet) = (worn(EquipmentSlot::Legs), worn(EquipmentSlot::Feet));
    let id = |stack: &Option<ItemStack>| stack.as_ref().map(|stack| stack.item.to_string());
    let chest = chest.as_ref().map(|stack| (&*stack.item, air_of(stack)));
    let full = rules::full_netherite_set(id(&helmet).as_deref(), chest, id(&legs).as_deref(), id(&feet).as_deref());
    if full { Flow::Cancel } else { Flow::Continue }
}

/// `ClientEvents.getFogDensity`: a diving helmet's wearer sees further under water, and through lava with the netherite one.
pub(crate) fn render_fog(client: &dyn mod_api::ClientHost, event: &mut mod_api::RenderFogEvent<'_>) {
    use mod_api::client::fog::FogType;
    let (water, lava) = (event.fog_type == FogType::Water, event.fog_type == FogType::Lava);
    if !water && !lava {
        return;
    }
    let Some(player) = client.local_player() else { return };
    if player.game_mode(client).is_some_and(|mode| mode as i32 == util::SPECTATOR) {
        return;
    }
    let Some(helmet) = client.living(player.entity()).and_then(|living| living.equipment(client, EquipmentSlot::Head)) else { return };
    let helmet = helmet.item().id(client);
    let fog = &mut *event.fog;
    if let Some((start, end)) = rules::clear_fog(&helmet, water, lava, fog.environmental_start, fog.environmental_end) {
        // Vanilla ends the sky and the clouds where the fluid's fog ends.
        (fog.environmental_start, fog.environmental_end, fog.sky_end, fog.cloud_end) = (start, end, end, end);
    }
}

/// What the boots add to the player's velocity this tick.
fn boots_kick(host: &dyn Host, boots: &str) -> Option<[f64; 3]> {
    let client = host.new_client()?;
    let base = host.new_host();
    let player = client.local_player()?;
    let entity = player.entity();
    let keys = *KEYS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let collision = player.collision_flags(client)?;
    let motion = rules::Motion {
        velocity: entity.velocity(base)?,
        // `EntityRef::on_ground` answers only on a server.
        on_ground: collision.below,
        vertical_collision: collision.vertical,
        swimming: entity.pose(base) == Some("swimming"),
        flying: player.abilities(base)?.flying,
        sneaking: keys.sneaking,
        sprinting: entity.is_sprinting(base).unwrap_or(false),
        jumping: keys.jumping,
        forward: keys.forward,
        strafe: keys.strafe,
    };
    if entity.is_in_water(base)? {
        return Some(rules::water_kick(&motion));
    }
    if boots != rules::NETHERITE_BOOTS {
        return None;
    }
    let lava = entity.fluid_heights(base)?.into_iter().find(|(fluid, _)| fluid == "minecraft:lava").map(|(_, height)| height);
    let was_grounded = LAVA_GROUNDED.swap(lava.is_some() && motion.on_ground, Ordering::Relaxed);
    let eye_in_lava = entity.eye_fluid(base).flatten().as_deref() == Some("minecraft:lava");
    Some(rules::lava_kick(&motion, was_grounded, eye_in_lava, lava?))
}

/// The tank the helmet is breathing from, and the air to show.
fn air_left(host: &dyn Host) -> Option<(String, i32)> {
    let helmet = host.equipment(EquipmentSlot::Head)?;
    let chest = host.equipment(EquipmentSlot::Chest).filter(|stack| tank::is_backtank(&stack.item))?;
    let client = host.new_client()?;
    let base = host.new_host();
    let player = client.local_player()?;
    let entity = player.entity();
    let abilities = player.abilities(base)?;
    if abilities.instabuild || player.game_mode(base).is_some_and(|mode| mode as i32 == util::SPECTATOR) {
        return None;
    }
    let breathes = || {
        let effects = base.living(entity).and_then(|living| living.effects(base)).unwrap_or_default();
        effects.iter().any(|effect| rules::BREATHING_EFFECTS.contains(&effect.id.id(base).as_str()))
    };
    let eyes_in_water = entity.eye_fluid(base)?.as_deref() == Some("minecraft:water") && {
        let [x, y, z] = crate::compat::client::player_eye(client)?;
        host.block([x, y, z].map(|v| v.floor() as i32)) != "minecraft:bubble_column"
    };
    let in_lava = entity.fluid_heights(base)?.iter().any(|(fluid, _)| fluid == "minecraft:lava");
    let air = rules::air_shown(&rules::Diver {
        helmet: Some(&helmet.item),
        tank: Some((&chest.item, air_of(&chest))),
        in_lava,
        eyes_in_water,
        breathes_water: eyes_in_water && (abilities.invulnerable || breathes()),
    })?;
    Some((chest.item.to_string(), air))
}
