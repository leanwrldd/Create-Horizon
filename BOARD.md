# Port Board export

Exported 2026-11-20 from the Port Board (`https://claude.ai/artifact/YGFoFYxhHFMELsUzYxt35D`, collection `tasks`). The board online is the source of truth; this is a snapshot so an agent can read the tasks.

85 rows. Each row: `id`, area, kind, test state, last commit, last update, then the notes.

## Changes since the export (2026-11-21/22, not yet written to the board online)

All of these are type-checked and unit-tested on `main`; none are built or played. Move each to "Written, waiting to
be played" unless noted.

| Row | New state | Commit |
|---|---|---|
| `clipboard-write` | fixed in code (`carried_stack` from `inventory_tick`) | 959d41f |
| `gap-recipes` | done in code: fan, crafter, mixer, press, saw, blueprint, filters on `recipe_for` | 190321f |
| `gap-neighbours` | done in code for ~20 blocks; diodes, observers, display link still poll on purpose | a250b0f, ca5e743 |
| `packages-2` | all seven blocks glued (Stock Link, Ticker, Requester, Item Hatch, Factory Gauge, Table Cloths, Shopping List) | 8e5e912, merge of packages-2b |
| `actors-left` | piston restart, seat riders, Roller, bells, campfires, dispensers done; left: clicking blocks on a structure, Deployer schematic printing | a74a675, 4c91851, 75e6f22 |
| `bug-chain-conveyor` | not reproduced by a glue test; reversal jump added; still To do (needs the in-game check in HANDOFF.md) | 69c1740 |
| `depot-press-vanish` | still To do; slot-before-data write order added as a possible fix | 6827498 |
| new: `toolbox-menu` | Toolbox opens a 9x4 chest view on the new API | 3780daa |
| new: `fluid-tanks-compat` | mod tanks readable on any side; vanilla tanks only where a `&mut` host is held | 3aa1e15 |
| `trains` | part 1 (track graph rules) in progress | |
| `ponder-anims` | in progress | |

| Status | Rows |
|---|---:|
| To do | 11 |
| Blocked (on Horizon itself) | 3 |
| In progress | 0 |
| Written, waiting to be played | 26 |
| Done | 45 |

## To do

### Roller, seat riders on moving structures, actors on gantry, rope pulley and elevator structures
`actors-left` · Contraptions · slice · compiles, not played · commit `0704d10` · updated 2026-11-18

Done 2026-11-18 (0704d10, unplayed): the Rope Pulley, Gantry Carriage and Elevator Pulley run actors (drills, saws, harvesters...), honour the stall, run the Portable Interfaces and draw the tool heads turning; a reversing pulley or gantry restarts its actors as Create does. Test plan: a drill on a rope pulley mining down into a chest on the structure; a saw on a gantry through a wall; a drill on an elevator cabin. Still left: the Roller (its wheel model is an .obj; needs a filter and mode stand-in), seat riders (seat.rs drops markers), clicking blocks on a structure, Deployer schematic printing, bells, campfires, dispensers; the piston doesn't restart its actors on reversal.

### Cart Assembler, minecart contraptions, Controller Rail, Minecart Anchor
`minecart-contraptions` · Contraptions · blocked · not tested · updated 2026-11-17

Blocked on the API: no hook can draw a structure on a vanilla minecart (mob_submit only covers mobs and players; world_submit draws sprite quads). Rules for the Cart Assembler are in rules/cart_assembler.rs. The untried route is block display entities riding the cart. Revisit with the new mod API.

### Clipboard keeps no pages
`clipboard-write` · Curiosities · bug · played in game · updated 2026-11-18

/clipboard add and show reply in chat, but the Clipboard keeps no pages: the content is written in inventory_tick through Host::carried_stack, a neutral compat gap. Needs item-slot writes from that hook on the new API.

### Mods can't read vanilla crafting, smelting, smoking, blasting or stonecutting recipes
`gap-recipes` · Engine · gap · not tested · updated 2026-11-19

Unblocked: the new API's LevelRef::recipe_for matches vanilla crafting, cooking (smoking, blasting), stonecutting and smithing, data packs included. Still to do: fan smoking and blasting (fan.rs), shapeless mixing, the blueprint's vanilla recipes (blueprint.rs), and replacing the baked stonecutting table. Hardness is now a content field.

### No neighbour-change events with a Host, so redstone and shapes are polled
`gap-neighbours` · Engine · gap · not tested · updated 2026-11-19

Unblocked: the new API has on_neighbor_change, and neighbor_changed gets a LevelTicksHost (wired in parts.rs). Still to do: find the redstone and shape code that polls each tick and move it to these events.

### Running boiler makes 2000+ water particles and drops FPS to about 30
`boiler-particles` · Kinetics · bug · not tested · updated 2026-11-16

Bug sweep found no particle code in steam/boiler/tank/pipe/pump modules; Horizon only splashes for things entering water. Needs an in-game look: particle type (F3), then remove pump and burner one at a time. The frame drop may be per-tick sync work, not particles.

### Package logistics part 2: Stock Link, Stock Ticker, Redstone Requester, Factory Gauge, Table Cloths, Shopping List, Item Hatch
`packages-2` · Logistics · system · unit tests only · updated 2026-11-18

Rules merged 2026-11-18 (55 tests; 1,503 in all): logistics_network.rs (Stock Link network, cached summaries, LogisticsManager order splitting, run_attempts), request_promises.rs, stock_ticker.rs (order list, crafting split, sale), redstone_requester.rs, factory_gauge.rs (storage monitor, requests, restocking, connections), table_cloth.rs (Shopping List, shop), item_hatch.rs; package.rs Summary extended. Left: the game glue and content after the migration, plus Factory Gauge arrows and relocation, the request screen's craftable counts, and placement helpers. Note: recipe_pattern and craft_entries put an empty key at empty slots; if the glue uses the same key, repackager.rs's pattern handling must skip it.

### Chain Conveyor: packages never leave the wheel (chains and Frogport attach fixed, not re-tested)
`bug-chain-conveyor` · Logistics · bug · not tested · commit `6784b13` · updated 2026-11-17

Fixed: chains drew nothing because draw_quad wants vanilla sprite keys without the namespace (block/iron_chain); Frogports now attach on their own every 100 ticks. Open: a 'depot' package stays looping on wheel A. A two-wheel rules simulation routes it fine, so the fault is in the glue or the game. Check in game: B's AddressFilter reads 'depot', A's routing table has 'depot', both Frogports say 'on a wheel'. Gap: ports don't jump to the opposite chain when a wheel reverses.

### Depot contents vanish under the Press with larger stacks
`depot-press-vanish` · Logistics · bug · played in game · updated 2026-11-18

Twice in the nightly playtest, a Depot under a running Press ended empty: 64 ingots, then 10. No item entities, nothing in the inventory, no log line. Runs of 3, 6 and 20 finished normally. Not reproduced on demand. Look at the press-to-depot output path for larger stacks.

### Ponder: Create-specific scene animations (arm, deployer, bearings, trains, particles)
`ponder-anims` · Ponder · slice · not tested · updated 2026-11-15

### Trains: track, stations, signals, bogeys, controls, schedules
`trains` · Trains · system · not tested · updated 2026-11-17

Needs the contraption engine. Saved for the end (user's call, 2026-11-17): not essential; do packages, schematics, contraption actors and the small leftovers first.

## Blocked (on Horizon itself)

### Mod fluids are drawn as their template (water)
`gap-fluid-draw` · Engine · gap · not tested · updated 2026-11-15

Horizon draws a mod fluid as its template; tracked upstream (#6301).

### Empty bucket doesn't pick up honey or chocolate
`gap-fluid-bucket` · Engine · gap · not tested · updated 2026-11-15

Horizon's docs say it should; looks like a Horizon bug.

### Copper shingles don't weather; no connected textures; metal scaffolding has no collision
`gap-weathering` · Palettes · gap · not tested · updated 2026-11-15

## Written, waiting to be played

### Gantries, rope and elevator pulleys, chassis, Super Glue, windmill and sails
`contraptions-rest` · Contraptions · slice · partly played · commit `26c0cce` · updated 2026-11-19

Chassis (slime/glue sides, Wrench range), Super Glue (two clicks, saved as a level attachment, dust preview), Windmill Bearing and 16 sails (1 RPM per 8 sails, max 16, 512 su/RPM), Gantry Shaft and Carriage, Rope Pulley with rope and magnet, Elevator Pulley and Contact. Played 2026-11-19 in the collision test: rope pulley up, down and reversing, set-down and lift-back (fixed c03746d); windmill with 12 sails at 1 rpm; elevator 10 floors down and up on redstone calls. Still untested: the gantry, glue dust and durability, chassis ranges.

### Flywheel, Sequenced Gearshift, Rotation Speed Controller, Contraption Controls
`contraption-misc` · Contraptions · slice · compiles, not played · commit `d9b0f44` · updated 2026-11-17

Flywheel (coasts with Create's chase), Sequenced Gearshift (5 instructions; empty hand moves a cursor, Wrench steps the field), Rotation Speed Controller (drives a large cogwheel at a Wrench-set target, second network solve), Contraption Controls (declared; nothing reads it until contraption actors). Kinetics core gained Joint::Sequenced and Joint::SpeedController. Test first: RSC at 16 RPM and overload, gearshift program and lever, flywheel coast and axes.

### Riders fall when a structure stops between cells
`collision-disassembly-shift` · Contraptions · bug · unit tests only · commit `28f890a` · updated 2026-11-19

Ported moveCollidedEntitiesOnDisassembly (28f890a): entities that collided within the last 3 ticks move with the snap transform (offset floor(anchor+.5), angle rounded to 90 degrees, windmill to 0), plus 1/16 up. The server moves mobs and items; the client moves the local player once, since the server skips players as Create does. 9 new tests. Not built or tested in game. To test: a pulley stopped at fractions .58 and .4 with the player on it; a piston at .6 and .4; a bearing at 30 and 50 degrees; a windmill; a cow and an item on a piston and a pulley; elevator and gantry; on-cell stops hop only 1/16; a player who left more than 3 ticks earlier is not moved. Left out: a controller broken without stopping gives no shift; sub-contraptions.

### Backtanks, Toolbox, Clipboard, Linked Controller, Potato Cannon, Extendo Grip, wands, bells
`curiosities` · Curiosities · slice · partly played · commit `35f4916` · updated 2026-11-19

Merged: Toolbox (16 colours; chest-view stand-in for the radial), Clipboard (/clipboard command stand-in), Linked Controller, Backtanks and diving gear, Extendo Grip, Potato Cannon, Peculiar and Haunted Bells. Played 2026-11-18: /clipboard add and show reply but keep no pages (see clipboard-write). Still to test: bells, controller binding, toolbox contents, diving gear, potato cannon.

### Sand Paper, Super Glue item, Crafting Blueprint, Minecart Coupling, Tree Fertilizer
`sandpaper-etc` · Curiosities · slice · compiles, not played · commit `8446839` · updated 2026-11-17

Done: Sand Paper and Red Sand Paper (hold 32 ticks, off hand or floor item, Deployer polishing), sequenced assembly (Precision Mechanism, Sturdy Sheet; progress component, bar and tooltip), fan smoking and blasting from baked vanilla tables (drop for recipe_for later). Unblocks electron tubes and the Mechanical Arm in survival. Still to do from this row: Crafting Blueprint, Minecart Coupling, Tree Fertilizer. Test first: polish rose quartz by hand, electron tube craft, precision mechanism line (component reaching the client), lava fan.

### Fluid pipes draw only their core: arms and rims at joins are missing
`pipe-attachments` · Fluids · bug · compiles, not played · commit `7f17471` · updated 2026-11-16

Ported PipeAttachmentModel: per-side NONE/CONNECTION/DETAILED_CONNECTION/RIM/PARTIAL_RIM/DRAIN/PARTIAL_DRAIN chosen in the rules crate (fluid_pipe_attachments.rs), stored as Rims NBT, drawn as partials by the block entity, plus the junction casing. Glass and encased pipes now get block entities. Test: pipes show arms and rims at joins, drains on tanks, partial rims on valves and smart pipes; check lighting and z-fighting; pipes placed before this build may lack a block entity.

### Smart Fluid Pipe ignores a lava bucket as filter
`smart-pipe-lava-filter` · Fluids · bug · compiles, not played · updated 2026-11-16

No lava-specific cause found. Click now follows FilteringBehaviour.onShortInteract (set to held item, empty hand clears, same item no change; wrench and arm don't set it); likely the old toggle plus the double click. Test lava, water, honey, same item twice, empty-hand clear.

### Tank bucket click stuck once on the last 1000 mB
`tank-last-bucket` · Fluids · bug · compiles, not played · commit `2f5dc13` · updated 2026-11-16

Tank now uses the shared click guard (click-dedupe). Re-test: 3000 mB, 3 buckets, three clicks.

### Hose Pulley, Portable Fluid Interface and Portable Storage Interface
`hose-pfi` · Fluids · slice · compiles, not played · commit `d6315cc` · updated 2026-11-17

Hose Pulley (drains or fills a fluid body up to 128 blocks, 10,000+ is infinite), Portable Storage and Fluid Interfaces (stall a piston or bearing structure facing a stationary one; funnels, chutes, pumps reach its chests, vaults and tanks; 60-tick timeout). Engine: Stalled flag, Fluid Tanks can ride in structures. Left: hoppers can't reach (Horizon), no arm point, gantry/rope/elevator don't stall. Test first: hose on a pond at 16 RPM, piston PSI with a funnel, PFI with a tank and pump.

### Bracketed fluid pipes: stop changing sides and only join along their axis
`bracket-pipes` · Fluids · bug · compiles, not played · updated 2026-11-16

Bracketed pipes keep their sides and join neighbours only along their axis; adding or removing a bracket refreshes neighbours. Test: bracket a straight pipe, place pipes beside it.

### Belt visuals: the belt doesn't scroll, dye isn't drawn, every casing draws as brass
`belt-dye-draw` · Kinetics · bug · compiles, not played · commit `2f5dc13` · updated 2026-11-16

Belt texture scrolls through draw_terrain_model uv_shift (in 9f42064), dyed sprites and andesite casing swap; rules in kinetics/belt.rs. Falls back to the still belt if the shift is refused. Test: does it scroll, right direction per facing and shaft sign, dye shows, andesite casing, no seam, frame time on long belts. Casing covers still not drawn.

### Deployer
`deployer` · Kinetics · slice · compiles, not played · commit `f17ffc8` · updated 2026-11-15

USE and PUNCH modes, held item, 167 deploying and 7 item-application recipes over belts and depots, hand drawn. No fake player: no enchantments on hits or mining. Filter: sneak-click off the hand with an item.

### Mechanical Crafter
`crafter` · Kinetics · slice · compiles, not played · commit `merged after ebf4b50` · updated 2026-11-16

Grids joined with the Wrench on face edges, items by hand/funnel/chute/arm/deployer/hopper, slot covers, craft when full or on a pulse, result to belt/depot/inventory. Vanilla crafting baked from prepared game data (1,202 recipes) because a mod can't read minecraft recipes on 9f42064; create:mechanical_crafting read from data. Test first: 2x2 planks grid into a chest, pulse with a partial grid, covers, no-match ejects, crushing wheel 5x5.

### Sloped, vertical and sideways belts; players and mobs on belts
`belts-iii` · Kinetics · system · compiles, not played · commit `2f481bb` · updated 2026-11-17

Connector lays upward, downward, vertical and sideways belts; items climb slopes; models, scroll, casings and Create's BeltShapes for all 160 states; players (client push message) and mobs (entity_push) carried, sneaking stops you. Processors, funnels and tunnels stay flat-only as in Create. Missing: belt slicer, pull to the belt's line, mob slowness. Test first: sloped belt carrying items, standing on a slope (smooth, no jitter), vertical and sideways models with casings, press on a flat belt still works.

### Gauges may turn the wrong way on the x axis
`gauges-clockwise` · Kinetics · bug · compiles, not played · updated 2026-11-16

Gauge X turn was mirrored; shared Dir::clockwise_about with vanilla's tables now used by gauges, drill, fan, valve, wheel and contraptions. Test: wrench a north-facing gauge on its east face: up, south, down, north.

### Depot refuses some stacks put on by hand
`depot-hand-load` · Logistics · bug · partly played · commit `2f5dc13` · updated 2026-11-19

Played 2026-11-18: iron ingots put on by hand in stacks of 3, 20 and 6 stayed on the depot, and an empty hand took the sheets back. Not retested: glass bottles x3 under a spout, the original failing case.

### Mechanical Arm
`mech-arm` · Logistics · slice · compiles, not played · commit `d6d2e00` · updated 2026-11-16

Selection by clicking blocks with the arm in hand (blue dust take, yellow deposit), round robin / forced / prefer-first via Wrench, redstone lock, jukebox dance, Create's arm drawing. Points: belt, depot, ejector, funnels, chutes, basin, burner, deployer, millstone, crushing wheel, upright saw, campfire, composter, jukebox, respawn anchor. Chests and vaults only via a funnel (as Create). Test first: selection and range, belt to depot hand-off, funnel into a chest, campfire/composter/jukebox (least certain).

### Item Vault, Creative Crate, Smart Observer, Threshold Switch
`vault-crate` · Logistics · slice · compiles, not played · commit `f17ffc8` · updated 2026-11-15

Written and checked (506 tests, clean type-check); not committed yet (waits for the Deployer). Stand-ins: crate item set by right-click; observer filter by sneak-right-click; Threshold Switch steps its thresholds on a plain right-click (the Wrench still turns it). Hoppers see only the vault block they touch, so the vault shuffles one stack at a time toward them. Connected textures not drawn.

### Andesite and Brass Tunnels
`tunnels` · Logistics · slice · compiles, not played · commit `1d9618b` · updated 2026-11-16

Placed on a belt (adds casing), shape by neighbours, flaps swing; Andesite splits one item to each side; Brass has all seven modes, groups, per-side filters (sneak-click a side), sneak-click top steps the mode. Belt got a crossing hook (Surroundings::crossing, AtTunnel). Test first: andesite cross splits a stack of 5, brass group split mode, mode text, entry filter holds items without sliding on clients, casing removal breaks the tunnel.

### Smart Chute reads as powered for a tick or two after placement
`smart-chute-race` · Logistics · bug · compiles, not played · updated 2026-11-16

Declared default is now powered=false (placement hook can't read neighbours). Test: place away from redstone, never shows powered; next to a lit lamp, powered within ~2 ticks.

### Girders, Copycats, Seats, andesite, brass and copper decoration sets
`palettes-rest` · Palettes · slice · compiles, not played · commit `0b8d5b9` · updated 2026-11-16

Metal Girder (wrench ends, extend by clicking, encased shaft), 16 Seats (sit via a marker and /ride, dye recolours), Copycat Step and Panel (material drawn squashed into the shape, Horizon can't crop a model). Andesite, brass and copper sets were already the bars. Test first: sitting on a seat (the marker/ride path is unverified), girder placement and connections, copycat materials.

### Ponder: orbit drag, Ctrl+scroll zoom, Comfy Reading, slide between scenes, hold W
`ponder-controls` · Ponder · slice · partly played · commit `7a579b1` · updated 2026-11-15

The MCP tools can't drag, hold modifiers or hold keys, so these need a person.

### Small leftovers: Vertical Gearbox, crushed osmium, Placard, Desk Bell, Filter and Attribute Filter, Tree Fertilizer, Crafting Blueprint, Minecart Coupling, Handheld Worldshaper
`small-leftovers` · Project · slice · compiles, not played · commit `90d6382` · updated 2026-11-17

Merged: Vertical Gearbox, the nine compat crushed ores (hidden), Placard, Desk Bell, List and Attribute Filters (accepted by every filter slot; off-hand click stand-in), Tree Fertilizer (/place feature, room checks apply), Crafting Blueprint (plate block, baked crafting tables), Minecart Coupling (velocity pull, not saved over a restart), Creative Worldshaper (no Flatten). Test first: filter editing and a filter in a Brass Funnel, placard and bell signals, coupled carts on rails, fertilizer on oak and 2x2 spruce.

### Empty-hand clicks fire twice on redstone parts
`click-dedupe` · Redstone · bug · compiles, not played · commit `2f5dc13` · updated 2026-11-16

Shared guard in util (click_repeated / click_taken / first_click; rule in rules/click.rs). Fixed lever, link, diodes, latches, bearing, piston, valve handle, deployer, burner, ejector, depot, hand crank, arm, basin, smart chute, content observer, creative crate, smart pipe; tank, drain, stockpile switch, millstone, saw moved onto it. Test: lever +1/-1, link sneak toggle, diode invert, bearing click, burner uses 1 fuel, depot keeps a stack.

### Display Link, Display Board, Nixie Tubes
`display` · Redstone · slice · compiles, not played · commit `ebf4b50` · updated 2026-11-16

Text drawn with Host::draw_text. Link: select target by clicking it with the link, then place on a source; right-click steps the info type, Wrench steps line/option. Sources: speedometer, stressometer, cuckoo clocks, smart observer, threshold switch, belt/depot/ejector items, seat rider, target block, nixie. Targets: signs, hanging signs, lecterns, nixie rows, display boards. Test first: nixie text orientation on floor/wall/ceiling, 3x2 board on 32 RPM joins and flaps, sign write reaching clients.

### Rose Quartz Lamp comparator reads 0 past the first lamp
`rose-lamp-comparator` · Redstone · bug · compiles, not played · commit `merged after 2f5dc13` · updated 2026-11-16

Cause inferred: lamps were told to update neighbours before the lit lamp's powering was set. Now all states are set first, then every lamp notifies. Test: 4 lamps in a row, comparator at the end, light the third: should read 13.

## Done

### Contraption engine, Mechanical Piston and Bearing
`contraptions-engine` · Contraptions · system · played in game · commit `0d01417` · updated 2026-11-16

Engine, Mechanical and Sticky Piston with poles and head, Mechanical Bearing. Tested in game at 8d883ba: extend, retract, sticky and slime ball, obstacle stop, slime structures, bearing turn and every set-down path, save and reload mid-stroke, breaking while running all work. No entity collision (Horizon).

### Moving structures are solid: stand on, ride along, get pushed (rules)
`collider-rules` · Contraptions · system · played in game · commit `2846c24` · updated 2026-11-19

Rules merged 2026-11-18 (2846c24): native/kinetics/src/rules/collider_obb.rs (Matrix3d, OrientedBB, CollisionList, ContinuousOBBCollider.collideMany) and collider.rs (StructurePose, ColliderFrame, collide_entity/collide_entities, contact point motion, broad phase, the local player's clipping rescue). 36 new tests, 1,448 in all. Left out: train damage, the remote player's lock map, packets and sounds (reported as outcome data). The Catnip helpers were checked against Catnip's source (ponder-common 1.0.85+mc1.21.1): rotate and rad matched; the angle lerp now works in doubles and AABB.contract sorts its corners. Next, after the migration: the glue (server mobs and items with set_velocity; the client's local player through [[native.mixin]] patches).

### Contraption actors (drill, saw, harvester, plough, deployer, funnels, controls), Sticker, Clockwork Bearing, Redstone Contact
`contraption-actors` · Contraptions · slice · not tested · commit `0884f11` · updated 2026-11-17

Actors run on piston, bearing and windmill structures, which hold still while one works. The Elevator cabin now uses a Redstone Contact. Roller, seat riders and minecart contraptions moved to their own rows.

### Piston sets the structure down one block short after a drill finishes a block
`bug-piston-drill-short` · Contraptions · bug · was broken in game; fix not played · commit `a26e7e1` · updated 2026-11-17

Not a bug: the glued chest above the drill met the cobblestone at y=201, and Create's collider stops the piston there. Pinned by a test. Re-test with the row above the chest cleared.

### Harvester on a Mechanical Bearing reaps nothing; its selection box is only the back plate
`bug-harvester-bearing` · Contraptions · bug · was broken in game; fix not played · commit `9df85c8` · updated 2026-11-17

Matches Create: a harvester moving back first sleeps (isActive). The rig's harvester faced south while moving north. Re-test facing north or with the motor reversed. The thin selection box is Create's own HARVESTER_BASE. Turn direction at +16 RPM not confirmed in game.

### Redstone Contact pair: both read powered=true but only some neighbouring lamps light
`bug-redstone-contact` · Contraptions · bug · not tested · commit `e3bd565` · updated 2026-11-17

Fixed: isSignalSource only while powered, as Create. The lamp pattern was most likely setblock'd lamps never checking their neighbours. Re-test placing the lamps first and the contacts last.

### Wand of Symmetry, Lectern Controller
`symmetry-wand` · Curiosities · slice · not tested · commit `fa59d37, c582097` · updated 2026-11-17

Wand: plane, cross and triple mirrors, block states mirrored, sneak-click stand-in for the screen; mirror drawn as outlines. Lectern Controller: used until you walk away; powered state gives no signal, pose not checked in game.

### Move to the official mod API (the arismoko API merged into Horizon)
`migrate-mod-api` · Engine · system · played in game · commit `93f43e1` · updated 2026-11-19

Done. Builds on the official Nightly 2026-11-18 (0b14f8a) and its published SDK (f018bc4); the old home-built developer version remains a fallback. Steps 1 and 2 are merged: 607 block Parts, 181 block entity Parts and 655 ItemParts; 70 of 75 old hooks wired through mod/src/compat. Played in create-new: the press, millstone, mixer, depot and hoppers, the goggles, cog placement, and collision. 13 of 147 old Host methods still return a neutral value: apply_screen_blur, block_entity_nbt, block_states, carried_items, carried_stack, data, fluid_extract, fluid_insert, fluid_tanks, held, open_menu_with_input, set_block_entity, use_as_player. New code goes on the new API directly. Unblocked by the new API: gap-recipes (LevelRef::recipe_for) and gap-neighbours (on_neighbor_change).

### Create's sounds packaged from the jar
`sounds` · Engine · chore · played in game · commit `df6a685` · updated 2026-11-15

### Settings panels: filter slots and scroll values on blocks
`value-boxes` · Engine · system · not tested · commit `4b97830` · updated 2026-11-17

Shared value-box system: boxes shown on look, outlined under the crosshair; filter slots set by right-click (empty hand clears); numbers and options set by holding right-click on the box and moving the pointer or wheel. Moved over: Smart Chute, Brass Funnels, Deployer, Smart Observer, Stockpile Switch, Smart Fluid Pipe, Brass Tunnel (side filters + mode), Saw recipe filter, Creative Motor and Speed Controller speed, Arm mode. Still stand-ins: Sequenced Gearshift, Display Link, Stockpile thresholds (screens in Create), Chassis range, Windmill direction, Contraption Controls. Flat-rectangle board (no Create textures); no clipboard copy or Ctrl bulk edit. Boards need a real mouse to test.

### Engineer's Goggles and their overlay
`goggles` · Engine · system · played in game · commit `baff9bf` · updated 2026-11-18

Tested in game on Nightly 0b14f8a: overlay on the Press reads Kinetic Stats / Kinetic Stress Impact / 128su at current speed. The lang showed raw keys until client_resources read through Host::resource (baff9bf). Not yet tested: the stressometer, boiler and tank overlays, or the head model.

### Contraptions have no entity collision: nobody can stand on, ride or be pushed by them
`gap-contraption-collision` · Engine · gap · played in game · commit `7a06ccd` · updated 2026-11-19

Tested in game (create-new, survival). Player rides a rope pulley and a piston up and down, and a bearing and a windmill around, with no fall damage. Mobs and items ride platforms and get pushed. Side collision blocks at the edge. Slabs use their real shape. The elevator runs 10 blocks with the rider. Frames p50 7.2 ms; no panics, and no moved-wrongly log lines. Fixed: a pulley couldn't lift its set-down structure (c03746d). Open: see collision-disassembly-shift. Untested: gantry, stairs while moving, LAN guests. One cow fell through a rising piston once, not reproduced.

### Spout, Item Drain, Fluid Valve and handles, Smart and Encased Fluid Pipes
`fluid-machines` · Fluids · slice · played in game · commit `0d01417` · updated 2026-11-16

Tested in game at 8d883ba: spout fills bottles and buckets on depot and belt, drain empties belt items and a clicked bucket, pump draws from it, valve opens and closes with rotation, valve handle turns, steps and dyes, smart pipe filter (water, honey), copper casing on and off. Leftovers are separate bugs (smart-pipe-lava-filter, depot-hand-load).

### Tank bucket click fills or empties exactly one bucket
`tank-bucket-fix` · Fluids · bug · played in game · commit `e639680` · updated 2026-11-16

Survival re-test at 8d883ba: exactly 1000 mB per click, one bucket used, no stray water. One stuck case left: see tank-last-bucket.

### Fluid Tanks, Creative Fluid Tank, fluid and glass pipes, Mechanical Pump
`fluid-tanks-pipes` · Fluids · slice · played in game · commit `0bb55b1` · updated 2026-11-15

### Honey and chocolate fluids with buckets
`honey-chocolate` · Fluids · slice · played in game · commit `0bb55b1` · updated 2026-11-15

Drawn as water and not picked up by buckets: Horizon gaps, see Blocked.

### Spout filling basins, cauldrons and campfires (BlockSpoutingBehaviour); potion filling recipes
`spout-blocks` · Fluids · slice · not tested · commit `6ea94c2` · updated 2026-11-17

Create 6.0.10 has no basin or campfire spouting; ported dirt to mud, farmland and cauldrons. Potion fluid id carries bottle and potion; glowstone, gunpowder and redstone filling work. Custom-effect potions can't be drained.

### Item Drain: hoppers and chutes can't insert; belt funnels don't take its output
`drain-hoppers` · Fluids · bug · not tested · commit `2d24f26` · updated 2026-11-17

Hoppers insert through a container slot, chutes through chute_inv, a pulling belt funnel on top takes the output. The top also accepts items (Create's doesn't).

### Shaft, cogwheels, gearbox, Creative Motor, Hand Crank, Water Wheel
`kinetics-core` · Kinetics · slice · played in game · commit `01352f3` · updated 2026-11-15

### Depot, straight Mechanical Belt, Mechanical Press
`depot-belt-press` · Kinetics · slice · played in game · commit `01352f3` · updated 2026-11-15

### Encased shafts and cogwheels, Clutch, Gearshift, chain drives, Speedometer, Stressometer
`transmission` · Kinetics · slice · played in game · commit `f920e85` · updated 2026-11-15

### Millstone and Crushing Wheels
`millstone-crushing` · Kinetics · slice · played in game · commit `f920e85` · updated 2026-11-15

### Encased Fan and Nozzle: pushing, pulling, washing, haunting
`fan` · Kinetics · slice · played in game · commit `f920e85` · updated 2026-11-15

No smoking or blasting: Horizon gives a mod no vanilla cooking recipes.

### Basin, Mechanical Mixer, Blaze Burner
`basin-mixer-burner` · Kinetics · slice · played in game · commit `f920e85` · updated 2026-11-15

### Mechanical Drill and Mechanical Saw (tree felling, cutting)
`drill-saw` · Kinetics · slice · played in game · commit `0bb55b1` · updated 2026-11-15

### Belts II: press over basin, belt and depot; belt hand-off; depot hoppers; casings and dye
`belts-ii` · Kinetics · slice · played in game · commit `0bb55b1` · updated 2026-11-15

### Boiler, Steam Engine, Powered Shaft, Steam Whistle
`steam` · Kinetics · slice · played in game · commit `df6a685` · updated 2026-11-15

### Wood cutting and concrete washing recipes (Create writes them at load time)
`runtime-recipes` · Kinetics · bug · played in game · commit `df6a685` · updated 2026-11-15

### Weighted Ejector, Turntable, Cuckoo Clocks, Large Water Wheel, brackets
`small-kinetics` · Kinetics · slice · played in game · commit `8d883ba` · updated 2026-11-16

Tested in game at 8d883ba: ejector target, throw of items and player, hand-off to depot; turntable spins a mob; cuckoo clock hands, noon bird and sound; mysterious clock explodes; large water wheel generates and breaks whole; brackets draw, drop and come off with the wrench. Not tested: ejector onto a belt.

### Chain Conveyor
`chain-conveyor` · Kinetics · slice · not tested · commit `3b35cd9` · updated 2026-11-17

Ported with package logistics part 1. Its in-game bugs are tracked in bug-chain-conveyor.

### Cog and shaft placement helpers with ghost preview
`cog-placement` · Kinetics · slice · played in game · commit `d4f9dd3` · updated 2026-11-18

Tested in game on Nightly 0b14f8a: ghost shows, small cog by cog, large cog diagonal to small, large on large turned 90 degrees, shaft extension, sneak gives normal placement, no stray predicted block, no panics. Ghost is outline plus fill, untextured (translucent model instances are refused). Not checked: sneaking at a cog's rim. A shaft-side centre click is a tie and goes east.

### Press head and mixer pole turning with the shaft; shaft joint twist
`draw-spin-order` · Kinetics · bug · played in game · commit `d057d50` · updated 2026-11-18

Press head moves straight up and down in game; the plain shaft joins the press and motor flush. The mixer pole is still unconfirmed: a block hid it in the test shots. A plain shaft into an encased shaft is untested. compat still() emits a zero-rate spin after a spin (0e61399); shafts take Create's 22.5 degree offset (d057d50).

### Sneak-clicking with the Wrench did nothing
`wrench-sneak` · Kinetics · bug · played in game · commit `209e76d` · updated 2026-11-18

Sneak-wrench did nothing on the new API: vanilla skips the block's useItemOn for a sneaking player holding an item. Fixed with ItemPart::use_on forwarding to the old hook, plus a plain-shaft and cog pickup branch and a player_break_block fallback. Tested in game: picks up a shaft in creative and returns it in survival; rotation works.

### Chute, Smart Chute, Andesite and Brass Funnels, belt funnels
`chutes-funnels` · Logistics · slice · played in game · commit `df6a685` · updated 2026-11-15

### Package logistics part 1: packages, Package Filter, Packager, Re-Packager, Chain Conveyor, Frogport, Postboxes, Cardboard Sword
`packages` · Logistics · system · not tested · commit `3b35cd9` · updated 2026-11-17

Addresses: /address with a package or filter in hand, a sign on a Packager, a renamed Name Tag on a Frogport or Postbox. Packages move through the packager's container slot (funnels, chutes, hoppers) and along chains. Thrown packages are item entities; no riding the chain; Chain Conveyor's .obj models not confirmed to draw. Postbox has no train link.

### Sneak-click at a Brass Funnel's edge can miss it
`funnel-edge` · Logistics · bug · not tested · commit `21f0786` · updated 2026-11-17

Create's mouth boxes stop 0.1 texel short of the sides; the outline now reaches them. Also added the empty-hand sneak-click that clears a Brass Funnel's filter.

### Materials: ingots, sheets, nuggets, crushed ores, foods, zinc ore and worldgen, casings
`materials` · Materials · slice · played in game · commit `f920e85` · updated 2026-11-15

### Building blocks: 364 palette blocks, ladders, bars, scaffolding, doors, windows
`building-blocks` · Palettes · slice · played in game · commit `f920e85` · updated 2026-11-15

### Ponder: library, 169 storyboards, 12 Horizon tutorials, press stroke
`ponder` · Ponder · system · partly played · commit `7a579b1` · updated 2026-11-15

### Ponder: clicking exactly on a timeline marker can pick the previous one
`ponder-marker` · Ponder · bug · not tested · commit `5708e7a` · updated 2026-11-17

Markers were drawn over the inner width minus 2 px but the pointer read over the full width.

### Delete the leftover target/fixcheck folder
`fixcheck-folder` · Project · chore · played in game · commit `81aee0b` · updated 2026-11-19

Deleted by the mixed-batch agent (it was an empty, ignored folder). Confirmed gone 2026-11-19.

### In-game test of f505e81 in create-dev, plus showcase screenshots
`native-build-pending` · Project · chore · partly played · commit `f505e81` · updated 2026-11-17

Tested in world test-1117. Works: piston drill into glued chest, Sticker, Clockwork Bearing, Schematic And Quill, Packager, Wand of Symmetry, Spout (cauldron, mud), hopper into Item Drain. Five bugs filed. Not reached: Saw, Plough, Postbox, Lectern Controller, potion fill, Arm, Crafter, Display Link, Tunnels, Goggles. Report: target/showcase/test-report.md.

### Redstone Link, Analog Lever, pulse repeater, extender and timer, latches, Rose Quartz Lamp
`redstone-parts` · Redstone · slice · partly played · commit `0d01417` · updated 2026-11-16

Tested in game at 8d883ba: link carries a signal 20 blocks, wrench toggles mode, pulse repeater back-only input and wrench delay, both latches, lamp lighting work. Broken: see click-dedupe and rose-lamp-comparator. Not tested: pulse delay/length timing, Pulse Extender, Pulse Timer.

### Schematicannon, Schematic Table, schematics, Schematic and Quill
`schematics` · Schematics · system · not tested · commit `33923ad` · updated 2026-11-17

Quill selects and saves .nbt files to <instance>/schematics; Schematic positions, rotates and mirrors with a box hologram; Table writes a file onto an Empty Schematic; Schematicannon prints in Create's order with gunpowder and adjacent inventories. Stand-ins: /schematic and /schematicannon commands, hopper-shaped menus. Not ported: material list book, entities, belts, air selection, block-model hologram.

### Schematic Table menu doesn't open; /give of a Schematic fails (Unknown item component 'create:schematic')
`bug-schematic-table` · Schematics · bug · not tested · commit `25a13dc` · updated 2026-11-17

Fixed: the table and cannon now use the crafting_table template, since Horizon opens a mod container's menu only when the template's class does. The Quill leaves those clicks to the block. /give can't take mod components (Horizon limit); /schematic give <file> added instead. Re-test that the crafting_table template doesn't also open a crafting grid.
