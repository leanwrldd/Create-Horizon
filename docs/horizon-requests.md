# Requests to the Horizon team from the Create port

> 🤖 Filed by leanwrldd's AI agent (Claude Code), for the Create port ([Create-Horizon](https://github.com/leanwrldd/Create-Horizon)).

Create for Horizon ports Create 6.0.10 to Horizon's native mod API. Nearly all of it is written. These are the engine
features it still lacks, checked against `main` at `db4cb1df96` (2026-12-08). Each says what Create does, what the port does
for now, and what would let it do it properly. Most important first.

**Where they're filed (2026-12-10).** First as one GitLab issue (21436, while Horizon was on GitLab). Horizon moved back
to GitHub, whose contributing guide wants one `mod API: ...` issue per ask, so they were re-checked against `main` at
`508368f` and re-filed one by one:

| Ask | GitHub |
| --- | --- |
| 1. Drawable mod entities (narrowed: `register_entity_renderers` exists, but doesn't draw general entities) | [#21564](https://github.com/horizon-rust/horizon/issues/21564) |
| 2. See-through world drawing | [#21565](https://github.com/horizon-rust/horizon/issues/21565) |
| 3. Mod fluid textures | Not filed: a content mod's `fluid/` declaration takes `sprite` and `tint` now |
| 4. Connected textures | [#21566](https://github.com/horizon-rust/horizon/issues/21566) |
| 5. Real item slots in mod screens | Not filed: mod menu types (`data/<id>/horizon/menu/`) with real slots and a mod `screen` exist now |
| 6. Moving a playing sound | Not filed: `sound_set_position`, `sound_set_pitch` and `sound_fade` exist now |
| 7. Moving colliders | Commented on the existing [#18408](https://github.com/horizon-rust/horizon/issues/18408#issuecomment-7598711303); the missing calls: [#27915](https://github.com/horizon-rust/horizon/issues/27915) |
| 8. Explosions | [#21567](https://github.com/horizon-rust/horizon/issues/21567) |
| 8. Map decorations with text | [#21568](https://github.com/horizon-rust/horizon/issues/21568) |
| 8. Another block's slots | Not filed: item capabilities (`level.capability(host, &ITEMS, ..)`) reach other blocks and hoppers |
| 8. Mod log output | Not filed: a mod logs with the `log` crate (`log::warn!`), as the modding book does |
| 8. `/give` with mod components | Not filed: not re-checked on `main` |
| 9. A declared `waterlogged` counts as lava (a bug) | Not filed yet: found 2026-12-26 |
| 10. A mod's damage type in `explode` spares players (a bug) | Not filed yet: found 2026-12-27 |

**Answers (checked 2026-12-26).** Done, and in the port's pin: #21564, #21565, #21566, #21567 (`explode`), #21568. #27915 was fixed
by a pull request merged on 2026-12-25 (#28199), after the pin and after `nightly-2026-12-25`. #18408 is open.

The sections below are the original list from 2026-12-08.

## 1. Drawable mod entities

**Create:** contraptions, trains, seats, packages, Super Glue and Potato Cannon shots are all entities with their own renderer.

**Now:** `declare_general_entity` gives a type with a record, a payload and a tick, but nothing a mod can draw with it.
So the port uses stand-ins:
- an invisible block entity "anchor" that is moved along with each train carriage
- a hidden chicken that carries minecart contraptions
- an armour-stand marker for seats
- a package made after the wandering trader (its goals removed, always a baby so that it offers no trades)

They cost a block entity per carriage, a vanilla mob per cart, and odd behaviour at the edges (view distance, saving,
other mods seeing the carrier).

**Ask:** a draw hook for general entities on the client, like the one block entities have (`BlockEntitySubmitEvent`: draw
models with a pose, widen the render box), plus a way to say the entity's bounding box and whether it can be ridden.

## 2. See-through world drawing

**Create:** the placement ghost for shafts and cogs is the block's own model, faded. The Schematic hologram, Super Glue
selection and the Wand of Symmetry preview are faded models too.

**Now:** `create_group` refuses models with see-through faces (`GroupError::Translucent`), model instances draw in a pass
without blending, and alpha only reaches faces with a tint index. `WorldQuad` is untextured. So ghosts are white boxes
and outlines. `SceneTexturedQuad` (new) does this for screens, but not the world.

**Ask, either one:** an alpha per model instance that blends, or textured world quads (`WorldQuad` with a sprite and UVs, the
world counterpart of `SceneTexturedQuad`).

## 3. Mod fluids drawn with their own textures (#6301, closed without the rendering step)

**Now:** a mod fluid is drawn as its template, so honey and chocolate look like water in the world. Tanks and basins draw them
with tinted boxes.

**Ask:** let a fluid declaration name its still and flowing sprites (and tint), as NeoForge's `IClientFluidTypeExtensions` does.

## 4. Connected textures

**Create:** casings, Item Vaults, Fluid Tank windows, Copper Shingles and the glass and framed windows join their textures
across neighbours.

**Now (2026-12-25): answered.** `Hooks::register_face_sprite_pickers` picks a face's sprite and UVs from its neighbours, and every
block but the Item Vault uses it. Still missing: a picker can't read a block entity's data, so what a tank, crafter or tunnel is
joined to is carried in block states of ours.

**Ask:** a client hook that picks a block face's sprite (or UVs) from its neighbours, or edit access to a block's baked quads per
position. `BakedQuadChange` on `main` may cover part of this: is it per position or per model?

## 5. Real item slots in mod screens

**Create:** the Toolbox, Schematicannon, Schematic Table, filters, Stock Ticker and Redstone Requester screens have slots you
drag items in and out of.

**Now:** mod screens show the inventory as a picture and take ghost-slot clicks, and the Toolbox uses a chest view as a stand-in.

**Ask:** mod menu screens that hold real slots synced with the server (vanilla's `AbstractContainerMenu` and
`AbstractContainerScreen`), with the mod drawing the background and extra widgets.

## 6. Moving a playing sound

**Create:** train and contraption sounds follow the moving structure (`SoundInstance` with a changing position).

**Now:** a looping sound is stopped and restarted where the structure is now, which clicks and loses its place.

**Ask:** a handle for a playing client sound with `set_position`, `set_volume` and `set_pitch`.

## 7. Moving colliders, in the API

**Now:** players stand on and are pushed by moving structures with `move_local_player_by`, `set_local_player_velocity` and
`set_local_player_on_ground` in `player_tick_post`, a payload that says so, and `serverbound_packet_body` to put the ground flag
into the player's movement reports. What is missing for that:

- a client hook between the local player's move and its report to the server (`remote_send_state`), so the server hears the
  position the structure put the player at, not the one before;
- a server call that sets a player's ground flag and resets its fall and its "above ground" tick count (Create sets
  `aboveGroundTickCount = 0`): a guest standing still on a structure in the air is kicked for flying after 80 ticks when
  `allow-flight` is off, and with the anticheat off any rider is (both seen);
- a way to tell the server's anticheat that a structure holds the player: its `ground` check drops the ground claim of a
  guest being carried, so the fall adds up and a fast ride down hurts (seen);
- on a client, reading the local player's `on_ground` and `fall_distance`, and resetting the latter.

**Ask:** a supported way to register a moving collision shape (oriented boxes with a velocity) that players, mobs and items
collide with. The missing calls above: [#27915](https://github.com/horizon-rust/horizon/issues/27915).

## 8. Smaller ones

- **Explosions:** a call to make one (cuckoo clock surprise, train crash). Done: `LevelRef::explode`, which the clock, the Fan Nozzle
  and a train crash use.
- **Map decorations with text** and a per-map store: train station markers on maps. `map_decorations` has no text.
- **Another block's slots:** list and insert into another mod's block inventory (cargo, chutes, funnels, Portable Storage Interface),
  and let hoppers reach a mod block's container.
- **Mod log output:** `eprintln!` from a native mod doesn't reach `latest.log`, which makes testers' bug reports miss our
  warnings. Is there a logger a mod should use?
- **`/give` with mod components:** `Unknown item component 'create:schematic'`.

## 9. A content block that declares `waterlogged` counts as lava (a bug)

**Seen (`fe2aeab`; the code is the same on `main`, 2026-12-26):** a block whose `state_properties` declare a boolean `waterlogged` is a
lava source while it's `true`. Breaking it leaves lava, it spreads lava, and water beside it turns to obsidian.

**Why:** `water_fluid_ordinal()` (`horizon-client/src/mod_content/block_rules.rs`) gives water's place in `FluidKind::ALL`, 2.
`exported_fluid` (`horizon-world/src/level/data.rs`) reads the game's registry ids, where 1 is water and 2 is lava. The test in
`mod_content_shapes_tests.rs` expects the 2. `FluidKind::Water.registry_id()` would be right.

**Now:** the port's blocks take their `waterlogged` from a template that has one (`minecraft:waxed_copper_grate`) instead of declaring it.

## 10. `LevelRef::explode` with a mod's damage type doesn't hurt players (a bug)

**Seen (`fe2aeab`, 2026-12-27, single player, survival, Normal):** the same blast (radius 3, four blocks from the player) with
`ExplosionSettings::damage_type`:

| `damage_type` | Player's health after | A pig beside it |
|---|---|---|
| `minecraft:explosion` | 9.8 of 20 | not looked at |
| `create:cuckoo_surprise` | 20 | dead |

The type is a registered one, in `#minecraft:is_explosion`, and `/damage @s 4 create:cuckoo_surprise` hurts. With `ExplosionInteraction::Block` and
`None` alike. Why isn't known: `explosion_hurt_player` (`horizon-client/src/game/entities/explosion.rs`) looks the name up as it does vanilla's.

## Already in Horizon (for the port to use; not asks)

- `fake_player` (at our pin): the Deployer uses items and hits through it. It answers nothing for a
  name that isn't a player's (1 to 16 characters, no space).
- `block_highlight` (at our pin): hide the vanilla outline over track while placing it.
- Key mappings with their bound key (at our pin): Linked Controller and train controls can follow rebound keys.
- `BakedQuadChange` (new on `main`): may let track be drawn tilted on slopes.
- `draw_scene_with_quads` (new on `main`): Ponder scenes can draw sprites.
- `entity_tick_each` (new on `main`).

The port is pinned to `nightly-2026-12-23-fe2aeab` (moved from `nightly-2026-12-06-11cd443` on 2026-12-24), the newest
build with a published SDK at the time. Features that are only on `main` wait for a later build with an SDK.
