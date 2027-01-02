# Handoff: Create for Horizon (Rust rewrite)

Written 2026-11-19 at `main` 28f890a; brought up to date 2026-11-22 at `main` 75e6f22 after an overnight run of agent
waves (summary under "Overnight 2026-11-20/21" below). Read this first (after `AGENTS.md`), then `README.md`, `MODULES.md` and `MIGRATION.md`. Then load
the `minecraft-horizon-modding` skill (`~/.claude/skills/minecraft-horizon-modding/SKILL.md`), which holds the API
notes, the play-testing recipes and every gotcha found so far.

## Goal

Rewrite the Minecraft mod Create (6.0.10) in Rust for Horizon, the Rust reimplementation of Minecraft Java
Edition 26.4.1 (`github.com/horizon-rust/horizon`). It's a fresh rewrite, not a fork of Delete228's mixin-based
port. Every value, recipe and rule is ported from Create's own source, never from memory.

## Where it stands

**Latest release (2026-12-24): `v0.1.0-beta7`** (mod 0.1.10, tag on `main`'s merge commit `c8e5b0b`), SHA-256
`f7e3c4b6…ff06`, for `nightly-2026-12-23-fe2aeab`, the first without a mixin. The published files were installed into a new
instance (3.5 minutes) and opened a world. Its registry update is horizon-rust/horizon-mods#3885. Not tried: building it on
another Nightly. Standing on moving trains and carts fails in beta7 and is fixed on `develop`, not released (below).

**Before it (the same day): `v0.1.0-beta6`** (mod 0.1.9, tag on `main`'s merge commit `eafa02f`), SHA-256
`c896ccb9…a434`, for `nightly-2026-12-23-fe2aeab`. The published files were installed into a new instance with launcher
0.2.112 (5 minutes) and opened a world. It is `create_rs` 0.1.9 in the registry (horizon-rust/horizon-mods#3872, merged the same day), and the launcher lists it.

**Released and in the registry (2026-12-20).** `v0.1.0-beta4` (mod 0.1.7, tag on `main`'s merge commit `7bb3073`) was
the latest GitHub release then: `create_rs.hmod` (4.3 MB, SHA-256 `12640c12…c076`), `install.ps1` and `install.sh`.
The same file is `create_rs` 0.1.7 in Horizon's mod registry (horizon-rust/horizon-mods#1934, merged 2026-12-20 after
the licence block on 0.1.6 was resolved). The registry's own index
(`https://horizon-rust.github.io/horizon-mods/index.json`) lists it, but the launcher doesn't take that file as it is:
it accepts only the index whose SHA-256 is in Horizon's signed record, `https://dl.playhorizon.dev/dist/registry.json`.
On 2026-12-20 that record was still the one issued 2026-12-14, so launcher 0.2.111 didn't show the mod, and
playhorizon.dev/mods showed its own copy from the same day. Only Horizon can sign a new record; clearing the
launcher's cache (`%APPDATA%\horizon\mod-browser\`) doesn't help. To see whether a version is out to launchers, compare
the record's `issued_at` with the merge date. A registry update is a PR to
horizon-mods changing `mods/create_rs.toml` (new `[[versions]]` entry: version, file, SHA-256, changelog), with the
GitHub release link and build proof in its description; reviewers check `MOD-POLICY.md` (licence item 3 is the one
that blocked 0.1.6).

**The package carries none of Create's All Rights Reserved files** (since #15 and #16). Textures, models, sounds,
language text and Ponder's `.nbt` structures come from the player's Create jar through `[[jar]]`; the mod reads
Create's words by key (`ClientHost::translate`, `goggles::lang`) and Ponder structures by path at run time
(`mod/src/ponder/structure.rs`, `rules/ponder_structure.rs`). `build_content.prune_jar_copies` drops every staged file
whose JSON equals the jar's and every language entry whose text is the jar's. Left under `assets/create/`: generated
item definitions, 106 block states refitted for Horizon, the Water Wheels' wood models (Create's model as `parent`),
Ponder storyboards with language keys, 27 language entries of the port's own, Ponder's two MIT interface sheets. Don't
add a copy of a Create asset back: the registry will refuse the version.

**Mod id `create_rs` since 0.1.6 (2026-12-08).** Horizon's registry keeps `create` for Delete228's archived port. The
manifest owns `namespaces = ["create"]`, so content stays `create:`. Block entity types register qualified ids,
`create:<name>`: a bare name would get `create_rs:`. `Hooks::mod_mismatch` resolves the old id. Played: the
`create-new` world `agent-test-1208`, saved under `create` 0.1.4, opened without the missing-mod question. Its depot
loaded as `create:depot`, a new motor turned a shaft at 16 RPM, and on save the world recorded `create_rs` 0.1.6.
The installers remove an earlier beta whose manifest says id `create` and name "Create (Rust)".

**Breadth:** every block and item that `python tools/progress.py` counts is there (243 of 243). It counts from a list written
by hand, so a thing left off that list is not missed: the Cardboard Armour was found that way on 2026-12-26.

| Area | Done | | Area | Done |
|---|---:|---|---|---:|
| Kinetics | 52 / 57 | | Contraptions | 39 / 42 |
| Materials | 19 / 20 | | Schematics | 5 / 5 |
| Logistics | 41 / 52 | | Curiosities | 12 / 13 |
| Fluids | 18 / 18 | | Palettes | 39 / 39 |

**Code:**
- **Rules:** `mod/src/kinetics` is about 79,000 lines of pure Rust with 1,647 unit tests.
- **Glue:** `mod/src/` is about 81,000 lines, with 147 machine modules in `mod/src/machines`. It runs on Horizon's new
  mod API. Older glue goes through the compatibility layer in `mod/src/compat`; new code is written on the new API
  directly.

**The mod API migration is done.** The mod is pinned to `nightly-2026-12-23-fe2aeab` (Horizon `fe2aeab`, Minecraft
26.4.1, moved from `11cd443` on 2026-12-24; before that from `f1bb66f` on 2026-12-09) and its published SDK. The pin is
exact: it moves in a pull request of its own (`AGENTS.md`, "The Horizon pin"), and the Horizon checkout the tools use
must be at the same commit.

**The mod has no `[[native.mixin]]` any more** (2026-12-24). `cargo horizon-mod check` calls it portable: "Carries forward
automatically across Nightlies while the API items it uses stay unchanged". Before that, a pin went stale in two to three
weeks: the launcher builds a mixin from the pinned game's source, and takes that source only while Horizon's signed list
(`https://dl.playhorizon.dev/dist/releases.json`, `objects`) names it, which is the three newest Nightlies.
v0.1.0-beta6 and older still have the mixin and that limit.

**Don't set `HORIZON_SDK_BASE`.** It was needed for launchers up to 0.2.108. With it set, `cargo horizon-mod` reads only a
releases list it already has, and refuses to download a new SDK ("run once without HORIZON_SDK_BASE").

**A mod's own screen opens only under the mod's id** (since the move to `fe2aeab`). `mod_screen_open("create")` is refused
without an error, because the running mod is `create_rs`; every screen uses `compat::MOD_ID`. After moving the pin, open
Ponder (K) and one machine's screen in game: the type-check and the tests don't see this kind of change.

**Played on `fe2aeab`** (`native-fe2aeab-bee45a2c8822`, 2026-12-24): a turning Mechanical Bearing platform carries the player,
a Press works on a Depot, Water Wheel wood, the diving gear under water, Ponder (library, category, scene), and the Sequenced
Gearshift, Display Link, Schedule, List Filter and Clipboard screens. The Station's screen (name, door setting) and the value
board were played on 2026-12-26 and 25.

**The local player on moving structures, without the mixin:** `solid::client::player_tick_post` runs Create's collider after
the player's own move, and moves the player with `move_local_player_by`, `set_local_player_velocity` and
`set_local_player_on_ground`. The server has been told the position and ground flag by then, so the client also says when it
stands on a structure (`create_rs:client_motion`, Create's `ClientMotionPacket`), and `serverbound_packet_body` sets the ground
flag of its next movement reports (`rules/client_motion.rs`). In single player the server reads the client's own player, so
only a guest or a dedicated server uses that half. What the API still lacks: `docs/horizon-requests.md`, 7.

**Played on `native-fe2aeab-cacb8fd40d4e`** (2026-12-24, single player, survival), beside the beta6 build with the same script:
twelve seconds on a turning Mechanical Bearing platform (16 RPM: radius and height steady, no damage), walking and jumping
on it, its sides pushing the player off a ledge, and a Sticky Mechanical Piston up and down at 16 and 64 RPM. A fall onto the
platform hurts as in vanilla (3 for 6 blocks, 7 for 10; the mixin's build took one less). After a fall
that hurt, the player sank one block into the platform. **Fixed on 2026-12-26:** the hurt makes the server send the player a
velocity, in single player still the fall's, and the player's own move took it through the structure, which is no block to it.
`solid::client::player_tick_pre` puts back the speed the collider left (`client_motion::kept_footing`). 50 falls of 4 to 10 blocks
at 16 and 64 RPM: only three at the platform's outermost corner missed it.
**Gantry, set-down, train and cart**, played on `native-fe2aeab-b6bceee29de2` (2026-12-24, single player, survival) and with the
same script on beta6. No panic in either log, and nothing differs between the two builds:

- **Gantry carriage: works.** Both ways along 14 shafts at 32 and 128 RPM, with no jitter and no damage; walking works, and a jump at
  32 RPM lands on it. At 128 RPM (a quarter block a tick) a jumping player isn't carried along and comes down beside a 3x3 deck.
- **Set down under the player: works.** A bearing's platform three times and the gantry's at each end: the player stays on it.
- **Train and cart: standing on them moving didn't work** (old bug, in beta6 and beta7). Fixed since, next paragraph.

**Standing on moving trains and carts** (`0577b72`, played on `native-fe2aeab-dc83eb43a98b`, 2026-12-24, survival).
What was wrong:

- **Train:** the client's collision read the pose saved in the anchor block, 40 ticks old at worst (up to 11.6 blocks off), while the
  drawing had newer news. Both now read the same pose (`train_draw`), the news goes out every tick while moving (every other tick
  shook the player in curves), it is keyed by the carriage and not by its anchor block, and the carriage stays solid while
  that block changes places.
- **Cart, thrown off at once:** its pose was reported after the player's pass, so it was a tick old there and carried nobody.
  The pass now asks for it first (`minecart_view::client_tick`), once a client tick.
- **Cart, thrown off now and then:** when the server is late, the cart catches up by a block or more a tick and left the player behind.
  `solid::client::take_along` takes who stands on it along first. The client also counts its own ticks now
  (`registry::client_now`): the server resets the game time, so two ticks could have the same one.
- **Set down under the player:** the server says so (`create_rs:set_down`, as `ContraptionDisassemblyPacket`), and the client holds the
  player until the blocks are there.

Played in single player:

- **Train:** two rides of 50 and 55 s (2 stations, 2 curves), one standing and one walking: never off the ground, height
  steady, no damage. Set down and built again under the player at B (on a build before the last cart fix).
- **Cart:** 30 s standing, 5 boardings in a row, 3 set-downs under the player, all without a fall. Walking on the 3x3 deck: 8 rides
  of 22 s in short steps and 8 of 25 s without a pause, about 830 steps, no fall. Two of 3 walks before those did end with
  the player on the ground; their place on the deck wasn't logged, and it didn't happen again, so why isn't known.
- **Cart with the processor overloaded on purpose:** 6 rides of 24 s without a fall (before the fix 3 of 5 fell). Of 18 boardings near the
  deck's edge there, one fell off, about 1.8 blocks from the middle of a deck that reaches 1.5.
- **Bearing, gantry and piston** as before.

Played as a guest on a local server (`allow-flight` on, operator for the test's commands): 50 s standing on the train, 3 cart rides
of 40 s, 5 boardings, 4 walks, 2 set-downs, without a fall. The server's anticheat still logs `claims the ground in the air`, as for
the other structures (below).

Played on 2026-12-26 (`native-fe2aeab-06c8baa083e9`): a train of two carriages down and up a slope of 4 blocks and round a curve, riding on
it; set down at the far station and built again there. That showed three faults, all fixed: 46 kinds of block entity sent the client no
data (curved track, station flags and markers, signal lights were invisible; `compat::events::whole_tag` is Create's default now, and a
test asks every block entity), bogeys hung a block above the rails (`carriage_pose::STYLE_DROP`), and there was no coupling between
carriages (`carriage_pose::coupling`, `train_draw::draw_couplings`).

Track preview, played on 2026-12-26 (`native-fe2aeab-ceafa71a427d`): with a picked track in hand the rails are outlined red or green, the ground
around shows where it can connect, the line over the hotbar says "Can Connect" or why not, survival shows the tracks it takes, and holding the
sprint key places the longest turn (`machines/track_preview.rs`, `rules/trains/track_preview.rs`; both the preview and the click ask
`track_item::attempt`). Sitting on a carriage's seat and driving from it works too. Also played since: too few tracks (gold count, refused),
girders and any other pavement in the off hand.

Paving (`TrackPaver`, `rules/trains/track_paver.rs`), played on `native-fe2aeab-dda0351c8603` in survival: stone under a straight run and a curve
(69 taken), slabs under a climbing one (86, doubled and in halves), walls beside a straight run (30); the counts matched the preview and were
taken from the inventory, then the off hand. A chest in the off hand is ignored. The vanilla blocks that can't pave (a block entity or no
collision) are a generated list: rerun `tools/content/_track_paver_facts_gen.py` when the game version changes.

Curves, played on `native-fe2aeab-65fafbfca62e`: broken by hand (survival with a pickaxe, creative) and by the sneaking Wrench, the tracks and
girders lie along the curve and the ground stays whole; a curve whose end block is removed some other way falls apart and drops its tracks; a
track, station or signal clicked on a curve no longer places a block as well. A signal's type changes with the Wrench.

Walking on a train, played on `native-fe2aeab-d813a3d3ce98`: riding round a bend holds its place; the one-block gap between two carriages is
crossed on foot at a standstill (about 20 times) and against the direction of travel at speed. Walking *with* the direction of travel the player
drops through the gap: `ContraptionCollider` only carries what touches a surface, so the front carriage pulls away. Create's rule, left as it is.

Crashes, same build: a train driven into a standing one derails both. The Wrench refused to put the moving one back ("Cannot relocate a moving
Train"), because `crash()` leaves its speed set and a derailed train no longer ticks; `Train::moving_speed` is what to ask now.

Test traps: `/train conductor` toggles, manual driving pauses the schedule (hand it over again), a relocated train lies *ahead* of the clicked
track, and a train with controls facing one way can't return from the end of a line.

Not checked: a dedicated server or a second player for any of this, the crack stages on a curve, the sounds by ear.


Played on 2026-12-26 (`native-fe2aeab-06c8baa083e9`, then `-a3d5c63b8459`): two signals on both sides of one track split it into two blocks; a train
waits before the red one while another stands in the block ahead, goes on when that train is gone, and the Track Observer pulses as it passes.
Driving by hand from either end: the click takes the controls clicked (before: the nearest carriage's first ones, so W and S swapped),
the schedule pauses, W/A/S/D, Space approaches a station (the bar turns from yellow to green), the wheel sets the throttle and leaves the
hotbar alone, Shift lets go; the driver's display (`train_hud.rs`) and the levers are new. `horizon-ctl scroll-at` turns the wheel in play;
window messages don't reach it.

Not played: a train set down under a guest; portals; sitting on a
carriage's seat; `allow-flight` off on trains and carts; a server far away (all tests had no delay).

**Known, not ours:** Horizon eases a cart's way unevenly: a plain minecart steps 0.40 0.40 0.53 0.53 0.53 0.00 blocks in six ticks,
and so does the deck with the player on it. It shows as a slight stutter; to be reported to Horizon.

**Open pipe ends and what flows in the pipes** (2026-12-26, played on `native-fe2aeab-edabfd29e1c8` and `native-fe2aeab-bfacebbd1bdf`,
single player, spectator, lanes of tank, glass pipe, pump, glass pipe, sink):
- `rules/open_pipe.rs` and `machines/open_pipe.rs` are Create's `OpenEndedPipe`. Seen: one source gives exactly 1000 mB, three in a row
  never run out, a waterlogged slab, full cauldrons (1000) and a full beehive (250) are emptied; a source is poured, a slab waterlogged;
  obsidian, stone and limestone where fluids meet; burning pig, campfire and candle put out, a pig set alight; swiftness, healing,
  harming, tea and milk on mobs. What an end holds is in the pump's `OpenEnds`. Not seen: the Nether, chocolate, spills on flowing fluid, players hit by it.
- Horizon's `FLUIDS` capability needs a registered fluid. Potions, tea and milk have none, so no pump moved them, even tank to tank.
  `compat/containers.rs` now asks the mod's own tanks directly, and writes the saved list of declared ones (basin, spout, drain). Another
  mod's tank still can't take them.
- `rules/pipe_flow.rs` and `machines/pipe_flow.rs` step Create's `PipeConnection` flows (one net for each level: next paragraph). A glass pipe gets `Flow` when a flow starts, stops or turns; the client works out the rest from `Since` and `Speed`. The pump's
  `Drips` make the drops on the client. Seen: water, lava, honey, tea, a potion and milk stream and drip in their colours; the glass empties
  when the tank does, when the pump stops or is broken; a reload keeps the stream; a pipe turned to glass is full at once. Left out:
  the drops on a pipe's rim, flows in Ponder scenes.
- Test traps: `mcp__horizon__play` needs `version` named, or it starts the stock nightly without the mod. A Creative Motor's
  speed is its dial, `ScrollValue` (an int): writing `GeneratedSpeed` does nothing, so these lanes ran at 16 RPM.

**One net of pipes for all pumps** (2026-12-26, played on `native-fe2aeab-c7af42213981`). Each pump used to move fluid by itself, from the
tank behind it to the tank ahead, so two pumps in a row passed nothing on. Now `rules/pump.rs` only says which pipe faces a pump presses on
and which ends it reaches (every 20 ticks); `rules/pipe_flow.rs` `Net` holds all of a level's faces, steps the flows and finds
the ends a source's fluid has got to; `machines/pipe_flow.rs` keeps a net per dimension, run by the first pump that ticks in a tick.
- Seen: two pumps 26 blocks apart carry 5000 mB, none lost; stopping or turning either stops the flow, and it comes back; a chain pours
  into the open; it goes on after a reload; two pumps facing each other pass nothing; water and lava meeting in a pipe make cobblestone; a shut valve
  and a Smart Fluid Pipe's filter hold a fluid back while the other branches run, and are read again every 20 ticks.
- Not seen: lava with honey or chocolate in a pipe, pumps in parallel, a chain partly in unloaded chunks, many pumps at once (no timing taken).
- The net isn't saved: pipes fill again after a reload. Valve rig: with `facing=up` the valve's shaft lies level, across the pipe, not on top.

**Hose Pulley** (2026-12-26, first played, `native-fe2aeab-bfacebbd1bdf`): goes down until solid ground and back up; five lava sources
gave exactly 5000 mB; it filled a five-block pool and stopped; over the sea it is infinite and the goggles say so. Nothing to fix.
Not seen: a reload, honey and chocolate, the wrench, filling an infinite body.

**Encased Fan on depots and belts, item tooltips** (2026-12-26, played on `native-fe2aeab-ecc2fb287036`).
- The fan only worked on items on the ground. Now it works on what lies on a depot or a belt in its line, or one block below a level
  fan's line (`rules/fan.rs` `handler_cells`, `carried_tick`; `belt::blow_on`, `depot::blow_on`). A carried stack remembers the air it has had
  (`FanProcessingType`, `FanProcessingTime`, as Create saves them); a press, deployer or spout clears it. Seen: raw iron blasted on a depot,
  17 crushed iron washed on a depot (153 nuggets and 14 redstone, the rest in its output buffer), 3 washed on a moving belt, cobblestone left alone.
- Soul fire's air blinds and slows mobs, and after 100 ticks makes a horse a skeleton horse with its name, saddle, taming and health; its armour drops.
- On the ground: washing, smoking and haunting seen; blasting not. Rig: a fan facing down blows at a *negative* speed.
- `machines/item_description.rs` (rules of the same name) adds Create's item tooltips: "Hold [Shift] for Summary", the Ctrl controls, and
  what a machine costs or gives in stress (figures with the Goggles on). The text is Create's own language file, read from the player's jar.
- Tooltip lines of the old hooks had red and blue swapped (`compat/items.rs` `packed`), and `Text` colours in chat and on the action bar were dropped
  (`compat/types.rs` `with_color`); both seen right now (filter, part-made mechanism, arm targets).
- Also played, nothing to fix: Sand Paper (off hand and floor), and sequenced assembly: three deployers over a belt, 6 sheets in, 5 mechanisms
  and a nugget out, 30 of each part used.

**What holds a structure together, and how a moving one looks** (2026-12-26, played on `native-fe2aeab-9171a052f056` and `native-fe2aeab-bb10bfdac4b5`).
- A windmill of plain sails was refused as one block: `rules/contraption.rs` `attached_towards` lacked most of Create's own blocks. Sails now
  hold on in their plane, actors, valve handles, links, diodes, bells, doors and ladders follow what they hang on, and a tank or vault moves
  whole. 49 sails give 6 RPM and 3072 su.
- Carried blocks drew only their plain model. Their block entities draw now too (`contraption::draw_carried`, rules `carried_block.rs`): a
  tank's fluid, a lever's handle, a gearbox's shafts. The client gets each one's update tag, without items.
- The game's `spin` takes one turn at a time and counts by the client's animation clock. A harvester's head ended the bearing's own turn for
  every block after it, and a bearing's angle was off by the clocks' difference. Actor heads are now turned by the pose, and phases go through `spin_phase`
  (the Flywheel too, its angle not looked at).
- **Connected textures on structures:** `connected_textures::keep_faces` keeps the baked faces of those blocks (`modify_baking_result`), and
  `rules/ct_faces.rs` picks each one's piece from its neighbours in the structure, once per structure. The game's quads are two-sided, so a block one can see into is drawn
  as copies of a one-face model (`create:block/unit_face`), which is one-sided. A new block with properties needs a line in `ct_faces::properties`.
  Seen beside the standing version, sliding and turning: casings, encased shaft, windows, panes, copper shingles, chassis, tank. Not seen: a train, trapdoors, crafters.
- The moving half of a Portable Interface reaches out and lights up.
- Played, nothing to fix: Clockwork Bearing, Super Glue, Radial and Linear Chassis (a sticky end only takes its own side), Sticker, both
  Portable Interfaces on a piston (20 items and 5000 mB out, then it goes on), Mechanical Crafter (5x5 wheel recipe, a group split and rejoined,
  Slot Cover, chute, a wrong recipe thrown out). `/setblock` over a crafter doesn't drop its cover.
- **Rope Pulley, elevator, Redstone Contact, gantry** (`native-fe2aeab-fbb621162894`, `-f450d21315fb`, `-3b0f6f7eb092`): all played. The coils and the elevator's belt
  scroll. Fixed: a stopped pulley drew a second magnet, a broken rope left the pulley's length behind.
- **Elevator floors:** the contact's screen (`machines/elevator_screen.rs`, rules `elevator_screen.rs`), numbers saved in the contacts (`number_column`), and
  the floor and dial on the cabin's Controls (rules `elevator_panel.rs`; `contraption_controls::show_floors` hands them to the Controls the cabin
  draws). The pulley sends the floors as one string, `FloorList`. Client and server each keep the wheel's choice by one rule. Survives a reload mid-ride.
- **A drill touching a block never set off** (gantry, piston, pulley): `blocked_by` now asks `World::clears` whether the leading drill, saw, plough, roller
  or harvester can take the block away, as `isCollidingWithWorld` does. Played on the gantry only.
- A gantry carriage goes on when its redstone is let go or the line grows (`gantry::queues_carriages`).
- Rig traps: a bearing's centre is its value box, click off it. A piston blocked on its first step says nothing, as in Create.

**Threshold Switch screen, Display Link sources** (2026-12-26, screen played on `native-fe2aeab-c13709ce1805`).
- The Threshold Switch has Create's screen (`machines/threshold_screen.rs`, rules `threshold_screen.rs`): the server sends what it reads every 10
  ticks while the screen is open, and each change goes back at once. Seen: items, stacks, flip, a tank in buckets, a Rope Pulley's height,
  the redstone. Belts, Depots and Weighted Ejectors: see "Broken blocks, observers and the Item Hatch".
- New sources: Elevator Contact, boiler, tunnels, package address, enchanting level, deaths, scoreboard (`rules/display_link_readings.rs`). What a tunnel's link
  counted is in its saved source (`Config::passed`), fed by `tunnel_cross.rs` through `display_link::items_passed`. Horizon can't list an
  objective's holders, so deaths and scores are those of the players online. All played on `native-fe2aeab-3f7165ea47cd`, on signs, with the
  colours of the boiler's bars and the tunnel's reset by redstone. Not seen: a boiler on a Display Board, an address on a Chain Conveyor.
- `display_link::notify_gatherers` had the link's facing backwards and never matched: Train Observers, stations and elevators waited for the
  5-second refresh. Fixed and seen on the elevator.
- A Large Water Wheel clicked on a bare floor goes one block higher when it has no room (`WaterWheelBlockItem`'s second try). Seen.

**Exact stops** (Create's `SequenceContext`; 2026-12-26, played on `native-fe2aeab-fd0570476f53`).
- A Sequenced Gearshift's instruction and a Valve Handle's turn say how far to go (`table::report_target`). The network hands it to what
  they drive (`Solution::driver_of`, `aim_at`), scaled by the gearing (`rules/sequence_context.rs`).
- Bearing, piston, pulley and gantry keep what is left as a `Limit` beside their snapshot (`kinetic::follow`, `limit_of`, `set_limit`), and
  their position is worked out at the capped time (`reached`), so the server and the clients stop at the same place. A new user of
  the snapshot has to go through each file's `offset_at` / `angle_at`, and a new snapshot has to take `sequence::rest`.
- Seen at 37 RPM: 90 + 90 - 45 degrees is 135.0; 1:2 gearing gives 180.0; a pulley's 2 - 1, a piston's 1 + 1 - 1 and a gantry's 2 blocks are exact.

**Clicks and Packagers** (2026-12-26, played on the same builds as the exact stops and the outlines).
- A Funnel, Super Glue or a Display Link clicked on a chest, barrel or depot no longer opens or fills it: `rules/click.rs` `skips_block`
  sets the click event's `use_block` to `False` on both sides (NeoForge's `setUseBlock`). Another such item goes in that table.
- Packagers and Re-Packagers are Mechanical Arm points; belts and arms use the same `packager::handler_insert` and `handler_extract`.

**Outlines** (2026-12-26, played on `native-fe2aeab-9695216c67c5`).
- `rules/outliner.rs` holds what Create's Outliner does (box or cluster, colour, width, face texture, fading, chasing) and
  `machines/outliner.rs` draws it. The server decides what is outlined and sends it (`outliner::show` with a group name; an empty list
  clears the group, which fades out; `flash` for a timed one). A new outline needs only that call.
- `machines/look_outlines.rs` has the ones that follow the player's view. Seen: arm points, chassis range, girder end, crafter edge, Super Glue,
  the ejector's target and arc, "no room" for a Large Water Wheel, a Display Link's target (a whole board as one box), a stock network, a
  Frogport's line to its chain. Not seen: a Postbox's target, a row of Nixie Tubes.
- The dust that stood in for them is gone, except where Create has particles itself.
- The Worldshaper's outline is a client's own: `outliner::show_here` (from `worldshaper::client_tick`) with `Shape::Hull`, whose faces are
  found once and then only moved. 32x32x32 costs no frame rate.
- Not done: Create's outlines for trains. Couplings have only dust in Create too.

**Belts changed by hand, and couplings** (2026-12-26, played on `native-fe2aeab-a8b7339bf0f2`).
- The Wrench shortens a belt or cuts it in two, a Belt Connector lengthens or joins belts, a Shaft goes into a middle block and comes out
  again, and a package in the hand goes on (`rules/belt_slicer.rs`, `machines/belt_slicer.rs`). Items stay where they lay. Seen on flat
  and rising belts, in Survival with the shafts and connectors counted, joined end to end and with a belt that ran the other way. Not seen:
  vertical and sideways belts, a belt with casings or tunnels on it.
- A block of a belt placed on its own takes itself down: lay test belts with two shafts and the Belt Connector, not with `setblock`.
- A minecart that is picked for a coupling has Create's dust and sparks round it, for the player who picked it alone, and the messages are Create's.

**Broken blocks, observers and the Item Hatch** (2026-12-26, played on `native-fe2aeab-79e00d122390` and `-a21b7225dc7f`).
- What a block holds beside its slots drops however the block goes, TNT and `/setblock ... destroy` too: Filters in value boxes, the Arm's
  item, a Basin's overflow, the Crafter's cover, packages in a Frogport, Packager or Chain Conveyor, the Item Drain, Placard and Brass Tunnel.
  `machines/removed.rs` hears it from `parts.rs` `pre_remove_side_effects`, which has no `Host` and names no level: what drops is queued there and
  spawned in `level_tick_post`. A block that swaps itself (`funnel.rs` `swap`) or that a structure picks up sets flag 256 (`SKIP_DROPS`), or
  its Filter would be there twice. Plain `/setblock` and `/fill` have that flag, as in vanilla. A new block with such contents needs an arm in
  `removed::inside`. Not seen: TNT on a Packager, Frogport or Brass Tunnel.
  A Chain Conveyor's chains go the same way, but spread along the line (`chain_conveyor::loose_chains`), and once when both ends go in one
  blast; played with TNT, by hand and in creative on `native-fe2aeab-6047ca6083dc`. Its shape is Create's wheel, the collision the block.
- A broken belt comes down at once, keeps its shafts and drops one connector and its items. With a connector in the hand, specks run from the
  first shaft to where you look: green where a belt can go, red where it can't.
- The Threshold Switch reads belts, Depots and Weighted Ejectors. An ejector whose stack size was never set reads 0, as in Create.
- The Smart Observer also reads a belt that stands still, the fluid in a pipe (`pipe_flow::arrived`), packages going round a Chain Conveyor
  and what a funnel moves (`content_observer::funnel_transfer`, called by `funnel.rs` wherever something went through, and for the Arm).
  All seen, the last three with a Filter that passes and one that doesn't; not seen: the Arm, and putting in by hand. A funnel's light
  lasts 4 ticks: slow the game with `/tick rate 4` to catch it.
- The Item Hatch has Create's filter slot, takes the whole inventory but the hotbar on a sneak-click (`rules/item_hatch.rs`; a block in the
  hand doesn't stop it) and says what it did. The Wrench picks it up with its Filter.
- List, Attribute and Package Filters stack to 64.

**Sliding doors and the Wrench** (2026-12-26, played on `native-fe2aeab-a7695fc27df3`, `-90b07acacce9` and `-e891d1769709`).
- The five doors slide, or fold (Andesite and Copper), open: `rules/sliding_door.rs` and `machines/sliding_door.rs`, each with a block entity. The
  standing model is the `*_door_hidden` one while a door moves or stands open (`visible=false`), and the leaves are drawn by the block entity.
  A pair opens together, by hand and by redstone. Seen: all five, their collision, placing and breaking, and a pair opened and shut on a turning bearing.
- A block with a block entity that is also seen on a structure needs an arm in `carried_block::draws_entity`, or it isn't drawn there.
- The Wrench picks up plain blocks of Create's when sneaking, and gives back what only a pickaxe would (`rules/wrench.rs`
  `drops_without_the_tool`): an Observer, a Hopper, rails, levers, redstone. Vanilla doors and trapdoors aren't on Create's list.
- "Release ... to Confirm" names the player's own use key (`Host::use_key_name`).

**Toolbox, and hoppers at a Portable Storage Interface** (2026-12-26, played on `native-fe2aeab-e891d1769709`, `-2d55cabfb7d8` and `-c2233677c05e` (`-36915e0e8e9f` for the links after a restart)).
- `machines/toolbox_access.rs`: hoppers, chutes, funnels and Packagers fill and empty a Toolbox by its compartments, a comparator reads it, an
  open screen follows, and its name and contents survive picking it up, pick-block and an explosion.
- The links of the hotbar are saved with the player (`create:toolbox_links`). A player's data belongs to `Holder::Player(uuid)`: what is set
  on `Holder::Entity` of the same player is accepted and never saved.
- A sneak click links once however long the button is held, and the client no longer shows a block placed.
- On a structure a Toolbox, a Depot and a Creative Crate are storage too (`portable_interface::slots_of_block`, now one list for trains and all
  other structures). A crate supplies what its filter says without end and voids what it is given.
- A hopper or another mod reaches the structure through the interface's `ITEMS` capability (`machines/portable_interface_items.rs`), and a
  comparator beside either interface reads 15 while it is linked. Hoppers try a move and undo it: whatever writes a structure inside a
  transaction uses `portable_interface_storage::save_in_doubt`, which keeps the cached copy out of use until the tick ends.
- Not seen: two players in one Toolbox, a Packager on one, a Creative Crate being filled, an interface on a gantry, rope pulley or elevator.

**Belts, tanks, engines and crushers on structures** (2026-12-26, played on `native-fe2aeab-d3b282c53af6`).
- A structure takes belts (always the whole belt), Creative Fluid Tanks, Steam Engines, Powered Shafts (as plain shafts, powered again where they
  land) and Crushing Wheel Controllers. The port's own list of blocks that stay behind is gone.
- **Fixed:** a tank or vault wider than one block that a bearing turned by a quarter or a half came down with its controller in the wrong corner,
  so the tank would split and keep only the fluid that fits (read in the code, not reproduced on the old build). The new smallest corner takes over (`rules/moved_multiblock.rs`,
  `contraption::settle_data`). Turned over, the blocks stand alone, share the fluid and join again (Create spills some of it).
- A belt's turn is worked out from the way it runs and its shafts' axis (`belt_slope::turned`), so its start stays its start; a belt that becomes
  vertical drops what it carries. A vault keeps lying flat when it is turned over (`axis=y` isn't a state of it).
- A Creative Fluid Tank gives its fluid without end through a Portable Fluid Interface and voids what is put in.
- Seen: a tank with 40 buckets, a belt with items, a vault, an engine, two wheels and a creative tank turned by a quarter and a half; a tank with 60
  buckets, a vault, a flat and a sloped belt turned over; a running belt pushed with its motor, running again after. Not seen: a belt with
  tunnels or funnels on it, a sideways belt, a belt on a train or a cart.

**Schematics print what blocks hold, and belts** (2026-12-26, played on `native-fe2aeab-961907436103`). Printed blocks used to keep their data for
five blocks only, belts were skipped, and Create's own blocks weren't turned right:

- **What is kept, turned and paid for** is one table, `rules/block_data.rs`: `safe` (filters, values, frequencies, targets, brackets, copycat
  materials, curves, chains, tank windows...), `turn`, `cost`. `rules/block_transform.rs` turns the states, for structures too. The Worldshaper
  and a Deployer with a Schematic use the same data.
- **Belts:** `rules/schematic_belt.rs`. The cannon prints the shafts, and the last one carries the belt with its casings. A belt the schematic cuts
  through leaves its shafts. A Deployer still leaves belts out, as in Create.
- **Curves and chains** whose other end isn't in the schematic are dropped (`schematic_printer::drop_loose_links`). `track::printed` and
  `chain_conveyor::printed` give the other end its half when it was printed first.
- **Seen:** one schematic (two cased belts, curve, two chained conveyors, arm, tank, Display Link, copycat, bracket...) printed in Creative unturned, turned
  90 degrees and mirrored, and by the cannon turned 180 degrees out of a chest: every setting and target right, and the items taken matched. After
  printing, a belt carried an item off, an arm moved items to its turned target, and breaking the curve cut the other end and dropped its 15 tracks.
- Seen later (`native-fe2aeab-6047ca6083dc`), printed by the cannon turned and mirrored: a station, a signal and an observer on their track (new
  ids), a Factory Gauge with its filter and network, sideways and vertical belts (they turn), track up a slope, and a train driven over a
  printed curve.

**Placed right at once, and the chassis turns** (2027-01-01):
- The Rotation Speed Controller, Sequenced Gearshift, Vertical Gearbox, gauges, Chute and Smart Chute get their state from `state_for_placement` instead
  of a second change after it (`line_up::state_at` reads a neighbour there). The Packager does too, for what the level knows as an inventory; the rest
  (a mod's container without an offered capability) is still found in `place_block`.
- A Packager isn't placed against a Portable Storage Interface, and the player is told. The placement hook has no player, so the message goes out at the
  end of the tick to the nearest one holding a Packager.
- A chute's shape follows the block above it in the same update (`update_shape`).
- The Wrench turns a chassis about the face clicked; the glue goes where it then joins another.
- Played on `native-fe2aeab-eb0cb973978e`: each of these beside nothing, a shaft or a cogwheel; a Packager by a vault, barrel, depot and interface; chutes
  on a side, under a diagonal one and with the target taken away; chassis turned, joined and picked up. (A click on the middle of a chassis' side is
  the range box's, as in Create.)
- A test script must know which game it drives: every game started by the launcher uses one `game-control.json`, and a second game quits at once while
  another holds it. Check the listening process' world and build, not that it is offscreen.

### An empty off hand is an empty hand (2027-01-02)
- Create's "click it with an empty hand" holds for the hand whose turn it is, and the off hand gets its turn when the main hand's item did nothing. So with
  a sword or an ingot in the main hand and nothing in the off hand, a click still starts a bearing. Here only an empty main hand counted.
  `RightClickBlockEvent::empty_hand` now says it for the clicking hand. It goes for the Mechanical, Windmill and Clockwork Bearing, Mechanical Piston, Rope
  and Elevator Pulley, Gantry Carriage, Millstone, Basin, Mechanical Saw, Chute, Nixie Tube, Display Board and the goggles on a Blaze Burner.
- **The off hand doesn't act when the main hand did something only the server knows of** (the Wrench on a bearing): the client sends the off hand's click
  all the same. `util::HandTurn` remembers the main hand's turn and `lib.rs` `right_click_block` ends the off hand's (`rules::click::off_hand_is_late`).
  A new way for a main-hand item to act on a click has to go through those wrappers in `lib.rs` and `parts.rs`.
- An Elevator Contact opens its screen whatever is held but the Wrench, as Create's.
- The Millstone was compared with Create's source: nothing else differs but what its header lists.
- Played on `native-fe2aeab-fd4ba27f6c14`, each with an iron sword in the main hand, first with a stick in the off hand (nothing happens), then with nothing:
  Millstone, Basin, Saw and Chute give what they hold, both bearings start and stop, the goggles come off a burner; the Wrench on a bearing with blocks
  round it doesn't start it; a contact opens for a block of stone (not placed) and not for the Wrench. Not tried: the piston, pulleys, gantry, Nixie Tube
  and Display Board with it, which ask the same, and a dedicated server. A click on a side's middle is the value box's, and a use button held for four
  ticks clicks again: test with `mouse right click`.

### Which actors turn on a moving structure (2027-01-02)

- **Clients are told what the Contraption Controls switched off** (`Moving::to_nbt(true)` writes `DisabledActors`, also before any click). A Drill, Saw,
  Harvester, Roller or Deployer that is off stands still; before, it kept turning for the player while it did nothing.
- The Controls' lamps on a structure follow a click, their button goes down, and **they are set down as they were switched** (`actor::keep_dials`): before, a
  structure that came to rest forgot the click.
- A Drill, Saw or Harvester pushed backwards rests, and a Roller's wheel turns the other way: pistons, pulleys, gantries, carts, carriages and bearings now say
  which way they go (`actor_draw::Motion::Along`, `Turn`). `rules::actor::Seen` decides, with the tests.
- A Saw facing up or down had no blade on a structure, and a level one's ran backwards.
- Played on `native-fe2aeab-1ca8e6e6b3f5`, no panics: a piston with Drills, Saws, Harvesters, a Deployer and the Controls, on, off, reversed and clicked on the
  way, then set down; two Drills facing opposite ways on a bearing.
- **Controls set to a door switch it on every carriage of the train** (`trains::switch_doors`, Create's special case); another filter only on their own. A
  carriage that is in another dimension at that moment (a train halfway through a portal) isn't switched here, where Create switches it.
- A clockwork bearing's hands tell their actors how they turn.
- Played on `14a58002f1f8`, no panics: a train of two carriages at a station, the doors shut by the first carriage's Controls and opened by the second's; two
  Drills on a clock hand.
- Not seen: actors on a moving train, carts, gantries and pulleys, a Roller. Left: an elevator's cabin doesn't say which way it goes, so its actors turn both ways.

### Shadows under items on belts, and the Deployer's moving hand (2027-01-02)

- Items on belts have Create's round shadow (`ShadowRenderHelper`), level and sloped: `rules/lying_item.rs` makes the picture, `item_look::draw_shadow` draws it
  with a dynamic texture (`create:item_shadow`). **Not in Ponder**: in a GUI scene the game draws a `textured_quad` of a dynamic texture from the item
  atlas, which gave stray coloured pixels round each item.
- A Deployer on a moving structure is drawn as `DeployerRenderer.renderInContraption` does: its hand reaches out over the middle of each block it passes, and knocks
  while the structure is held still. Its shaft turns at the actor's speed. What it holds isn't drawn there, as in Create.
- Played on `native-fe2aeab-427dfb51e781` (shadows) and `fa70cd9e78fa`, no panics: Deployers facing up, south and east, both modes, on a piston; on a bearing;
  held still with a wooden pickaxe at obsidian; the Funnel's and the Deployer's first Ponder scenes.
- Not seen: a Deployer on a train, a cart, a gantry, a pulley or an elevator, and its Ponder scene on a structure.

### Dispensers on moving structures (2027-01-02)

- A Dispenser on a structure threw out everything but TNT and spawn eggs as an item. Now it does what Create's does (`AllMountedDispenseItemBehaviors`, and the
  game's own behaviours through `DispenserBehaviorConverter`): `rules/mounted_dispense.rs` says what each item does, with which power and spread and where it
  starts; `machines/mounted_dispense.rs` does it; `actor_more.rs` picks the slot and puts away what is left.
- Filled buckets and bottles go into the Dispenser, then the structure's storage, else out. So one filled at one cell may be dispensed at the next, as in Create.
- **A campfire counted as an inventory** for the Dispenser, chutes and funnels (it saves what cooks on it as `Items`). `chute_inv::items_of` leaves it out now.
  Only the Dispenser was checked with it in the game.
- A full container in front now keeps the item in the Dispenser. Create's own blocks (Depot, Vault) aren't containers to it, as in Create.
- Played on `native-fe2aeab-d37d90114032` and `c49908401a38`, no panics, a piston carrying up to nine Dispensers: every projectile, picking a tipped arrow up
  again, buckets with water, lava and powder snow both ways, bottles on a nest and water, fire and soul fire, campfires, candles, a flint and steel breaking,
  bone meal on wheat, shears on a hive and a sheep, helmets on a zombie and an armour stand, minecarts on and over a rail, armour stands, rockets, fire
  charges, TNT, cows, full hoppers, chests, a Dropper.
- Not seen: a boat put down from the side (one facing down over water was), TNT lit by flint and steel, a filled bucket going into the structure's storage,
  dispensers on trains and carts.
- **The rest of the game's behaviours**: a bucket with a creature in it (with its name, age, colours and size), shulker boxes with what is in them, heads and
  skulls on whoever can wear them, a pumpkin or a wither skeleton skull that finishes a golem or a wither (`rules::waits_for_head`, in any direction), glowstone in a
  respawn anchor, honeycomb on copper (Create's too, the block's shape kept), a brush on an armadillo, chests on tame donkeys, mules and llamas, saddles, horse
  armour, llama carpets, a bottle of water on dirt. A hive that is emptied lets its bees out, by day, in the dry and with its front free.
- Played on `10e350e9c8e2`, no panics, all of the above with a piston. Not seen: harnesses, nautilus armour, skulls on a player. Known differences are at the top of
  `machines/mounted_dispense.rs`.
- For a test rig: a Dispenser keeps the last item of a stackable kind unless the structure can refill it, as in Create. Give it more than one.

### Belts move what stands on them (2027-01-02)

- `BeltMovementHandler.transportEntity` is ported whole. Before, a belt pushed: an entity eased up to speed, drifted off to the side, and a player's push came
  by message from the server (`create:belt_push`, gone). Now it moves them, so 48 RPM is a tenth of a block a tick from the first tick on.
  - A player is moved by their own client after their own move (`belt_carry::client_tick`, `move_local_player_by`), everything else by the server after its
    tick (`EntityRef::displace`), with the pull to the middle, the stop behind what is in the way, Slowness for mobs and a step height of a block.
  - A belt holds on for a tick after the last touch, a slope for three (`rules::Riding`).
  - On the server a belt makes a player forget their fall only from the second tick on it: the game hurts them for the landing after `player_tick`.
- Differences: a boat or cart with a player in it isn't moved (their client drives it, and a client mod can't move a vehicle); what another rider sits in is
  pushed as before; experience orbs stay (the game doesn't tell of their ticks); a mob that moves by itself counts as walking.
- Played on `native-fe2aeab-74f08ff949c7` and `cdcb35d21dcf`, no panics: player, zombie, pig, armour stand, boat and cart on a flat belt at 48 RPM, the player at
  256; a slope up and down; a queue of three zombies at a wall; sneaking, walking against the belt; falls onto a moving, a stopped belt and stone.
- Not seen: a second player on a belt, a dedicated server, diving boots and the cardboard set on the new code.

### Crushing Wheels take mobs and players in, and a saw opens packages (2027-01-02)

- **Crushing Wheels:** what is being crushed sinks through the wheels, a fortieth of a block a tick, and comes out on the other side (`entityInside`'s
  `makeStuckInBlock`, the empty `getCollisionShape`). Before, a mob stood on the gap and took its hits there, and a player was never moved at all.
  - A mob is put a hundredth of a block past the controller's surface (`rules::step_in`), which then no longer stops it.
  - A player gets `set_collision_exclusions` for the controller's cell on both sides, and their client holds the sinking speed (`player_tick_pre`; the server's
    message is `create:crushed`). It must be set right before they move: every hit sends the server's knockback, which threw them a block down.
  - The server closes the hole again three ticks after the wheels last held them; the client lets go by itself when it is four blocks away.
- **Saw:** a package that a hopper, belt or arm puts on the blade is opened and everything in it goes on (`SawBlockEntity.applyRecipe`); it was cut like any item,
  so it came out as it was. The saw keeps 32 slots now, as Create's: nine held eight results. A sideways saw takes an item from a hopper, as from a belt before.
- A broken saw does drop what it holds; the header said otherwise.
- Played on `native-fe2aeab-d99f9f3a88fa` and `463755a4eb61`, no panics: a pig, a zombie and an Iron Golem (too wide, stays on top, as in Create), wheels facing
  down, up and sideways; a player with 200 health all the way through at Create's speed and hits, one who died in it, the floor solid again after the wheels
  stopped; a package of nine stacks from a hopper; saws broken with items on them.
- Not seen: a second player being crushed, a package from a belt or an Arm.

### A Clockwork Bearing's hands are structures like any other (2027-01-02)

- Both hands are solid, carry who stands on them, can be clicked (chests, seats, levers), and run their actors and Portable Interfaces. Before, everybody fell
  through them and a drill on one did nothing.
- A controller can have two structures: the minute hand has a key of its own (`clockwork::minute_key`, a place above every world) and is saved as `Minute`.
  `contraption::saved_as(key)` says which block and which name a key stands for; whatever reads or writes a structure goes through it (`engine::live`,
  `actor`, `structure_click`, `portable_interface_storage`), and `solid::structures_of` lists a controller's.
- Each hand is held still on its own (`Clock::held`, `isStalled`): a drill at work on the minute hand doesn't stop the hour hand.
- The clock knows a day that stands still (`DayFrozen`, `Clock::day_from`): with the daylight cycle off the minute hand swung to and fro, up to 36 degrees every
  five seconds. `/time set` shows within a second.
- **Who sits on a structure lands on their own seat** wherever it goes (`seat::landed`, from every set-down). They looked for the nearest within two blocks of
  where they were, so a windmill or a clock that went back upright from a slant left them sitting nowhere.
- Played on `native-fe2aeab-294a0b3284ee` and `feb3528a3a53`, no panics: standing on the minute hand up and down, a pig, set down on it from 36 degrees; a chest and a
  seat by click; a drill through deepslate (that hand waited, the drop went into its chest); an interface at the full hour (20 diamonds through a hopper, then
  on); a Redstone Contact on the hour hand lighting a lamp at six and not at seven; a save and relaunch sitting on the slanted hand; a windmill's seat.
- Not seen: a Deployer or a Lever on a hand by click, a second player on one.

### Ferris wheels: bearings that keep their load upright (2027-01-02)

- A Mechanical, Windmill or Clockwork Bearing on a turning structure, facing along the axis the structure turns about, holds its load upright
  (`BearingContraption`'s `StabilizedContraption`, a contraption of its own in Create). Before, its load was part of the wheel and turned over with it.
- Here the load stays in the structure's `Moving` as a part (`Moving.hung`, `rules/stabilized.rs`): which bearing, which cells. The part's pose is the structure's
  with the turn undone about the bearing. What asks where a block is goes through that: the drawing (`draw_turned`), the collision (`solid`, one `Part` each, kept in the
  registry under `stabilized::part_key`), seats, clicks, actors, Portable Interfaces, and setting down (`place_in_world` places each part on its own).
- Also on a Clockwork Bearing's hands, and on a cart for bearings facing up or down. The bearings' own tops are drawn on a structure now; they were missing.
- **Setting a structure down left the mobs on it behind**, where its blocks no longer were: `forget_live` dropped the collision entry before the mobs were moved with it.
  Every `set_down` now calls `solid::server::controller_set_down` with the transform its blocks got, before `forget_live`. Players were moved already (by their client).
- Played on `native-fe2aeab-9a76c74cad37` and `effcc34009ee`, no panics: a wheel with four cabins both ways; standing in a cabin for a full turn and being set down in it; a seat; a
  cow and pigs; a chest (contents kept, the drill's cobblestone put in it); a drill under a cabin; a bearing held by a cabin; set down at a quarter turn; a save and
  relaunch mid-turn; a clock hand's load; a cart's round a bend; a pig on a plain turntable set down at 65 degrees.
- Not seen: windmills as the wheel, the elevator's, gantry's and pulley's mobs as they are set down (same call), a second player in a cabin.
- Known differences: the load shares the structure's storage; on a cart a bearing facing sideways doesn't hold its load upright.
- For a test rig: place the Creative Motor with its speed in the `setblock` (`{GeneratedSpeed:2.0f,ScrollValue:2}`); one set afterwards runs at 16 RPM for a tick or two.

### How items lie on belts, depots and the like (2027-01-01)

- `rules/lying_item.rs` and `machines/item_look.rs` say how an item is drawn on a belt, depot, ejector, Item Drain and saw, as Create's renderers do:
  buckets, bottles and what is tagged `create:upright_on_belt` stand facing the viewer (redrawn each frame, not kept); packages are full size and nearly
  square; an item with a solid model lies in a small heap, a flat picture in a fan.
- **Solid or flat** (`isGui3d`) is read from the item's own definition and models, since the game doesn't say. So a sapling, hopper, door or lantern is flat
  and a Wrench solid, in filter slots, Table Cloths, the Arm's claw, the Deployer's hand and held tools too. `placard.rs` and `redstone_link.rs` still go
  by "is it a block".
- **Ponder** drew every belt and depot item flat. It uses the same drawing now (`render::store_lying`), moves items between ticks, and draws an item in the
  air like the game's item entity. Deliberate difference: upright items face the scene's viewer. Create's turn to where the player's camera is in the world.
- Played on `native-fe2aeab-2113d2fefe0f` and `9f22e2022e98`, no panics: thirteen items on depots, upright ones from three sides, a level and a sloped belt,
  the drain, an ejector, funnels' filter slots, Ponder's Item Drain, Depot and saw scenes.
- Not seen: a package on a saw, a depot's output ring with bottles, the Arm's claw and the Deployer's hand with a flat block, a Table Cloth after the change,
  Ponder's sloped belts.

### Hoppers on belts, the tunnels' item handler, belt funnels on a saw (2027-01-01)

- **Hoppers ignored belts** until now: a hopper over a moving belt kept its items and one under it took none (seen on `611c66485b72`).
  `machines/belt_items.rs` is the belt's one-slot handler (`ItemHandlerBeltSegment`), as the game's `ITEMS` capability and for Create's own blocks
  through `chute_inv`. An Andesite Tunnel answers with the belt under it. A Brass Tunnel that distributes takes a stack when it holds none
  (`BrassTunnelItemHandler`, `State::handler_takes`); taking out is always from the belt.
- So a funnel on a belt's side takes items off it, and a Smart Observer or Threshold Switch reads a tunnel.
- **Upright saw:** belt funnels stand on it. A pulling one facing against the way the items leave takes the results into the inventory behind it
  (`tryExportingToBeltFunnel`); a full inventory or a powered funnel holds the saw up. A pushing one feeds it.
- Played on `native-fe2aeab-2288d5fb5688`, no panics: 40 ingots from a hopper over a belt into a hopper under it, all 40; 12 into a Brass Tunnel, shared
  between two depots and the belt, none lost; an Andesite Tunnel passing 12 on to the belt; both funnels on saws, a full chest, a powered funnel, each
  then released; an andesite funnel on a belt's side; a Smart Observer on a Brass Tunnel lighting once for each stack.
- Not seen: a Threshold Switch on a tunnel, another mod's pipes on a belt, a chute over a tunnel, the saw with a brass funnel.

### The old click controls are gone

- **Sequenced Gearshift, Display Link and Filters** take the clicks they take in Create. Before their screens worked, a cursor, the Wrench, a name tag and
  an item in the other hand edited them. Now any item opens the gearshift's and the link's screen (not the Wrench, nor a kinetic block clicked on a shaft end),
  the Wrench turns both, and a Filter opens its own whatever the other hand holds. A client is told too (`rules::click`, `click_client.rs`).
- **A station summary's two columns** are two number inputs, saved as Create's `NameColumn` and `PlatformColumn`. A link saved with the old `Layout` number
  keeps its columns (`trains::display::old_layout`).
- **Item Drain:** a funnel on a side takes the item out (`item_drain::handler_extract`, `chute_inv::{slots, take}`). A hopper still can't: the game moves its
  items by container slots, and the held item isn't in one.
- Played on `native-fe2aeab-701ec110c4d5`: each click above, the columns scrolled and saved, an old link; andesite, brass and belt funnels on a drain, one below
  it (takes nothing).

### CI was red from 2026-12-26 to 2027-01-01
- Nobody looked, so a week of pushes to `develop` went out with it red. **Look at the run after each push** (`gh run list --branch develop`): a release runs the same checks and is refused.
- `tools/check_ids.py` fails on every new channel or name of ours until it is in `tools/ids_outside_registries.txt`, with its reason.
- `cargo horizon-mod check` compiles the mod for wasm too, though it is only built natively, and there is no way to opt out. Horizon's wasm API has no `entity_part` and no
  `clipboard_text`: those two calls are behind `cfg(not(target_arch = "wasm32"))`. Locally: `cargo check --lib --target wasm32-unknown-unknown` in `target/check-all/mod`.

### The recipe book (2027-01-01)
- **No Create recipe ever reached the recipe book in survival:** the package had none of Create's unlock advancements. It has 1,005 now, from
  `tools/recipe_unlocks.json` (the other 43 of Create's are for recipes that need another mod) through `tools/content/recipe_unlocks.py`. The game's condition is `recipes`; 1.21.1 says `recipe`.
- **36 recipes have Create's ids now** (`create:crafting/kinetics/shaft`, not `create:shaft`), which the unlocks name. Data packs that replaced one under the old id must follow.
- `gen_content.py` stops when an unlock names a recipe the mod lacks (`check_unlocks`).
- Played on `native-fe2aeab-611c66485b72`, no panics: holding Andesite Alloy teaches its 43 recipes with the toast, the book lists them, and a click on the Shaft lays it out to craft.
- The log says "unknown load conditions [neoforge:tag_empty]; file left out" for 27 crushing recipes of other mods' ores at every start. It is right to leave them out.

### Table Cloth shops, the stock keeper's hat, and the Weighted Ejector's funnel (2027-01-01)
- **The price tag is a value box** (`Slot::PriceTag`, `FilterKind::Price`, `Behaviour::Price`): click it with an item to set the price, hold for the amount (1 to 100), an
  empty hand clears it; only the owner can. It hangs in front, or lies on top where a block stands in front. `/cloth price` and the sneaking click are gone. Saved as
  `Filter`/`FilterAmount`; the old `PriceItem`/`PriceCount` are read once.
- **The part of a cloth that hangs down can be looked at** (`rules::overhang`, `table_cloth::aimed`): outline, tag, strip and the use button. The game never asks the cloth about
  those cells, so mining and placing there still go to the block behind, and its outline shows while the value board is open.
- **Breaking a cloth lost what was laid out on it.** It drops now, and a shop keeps its order in the item. Tooltips for the Shopping List, a programmed cloth and the Requester.
- **The stock keeper's hat** (`train_hat.rs`, `rules::Hat`): on the rider of a Seat beside exactly one Stock Ticker, and on a Blaze Burner beside one, which looks lit too. A head
  that wears something gets neither hat.
- **Weighted Ejector:** goes off into a belt funnel on top that faces against the throw (if that takes the whole stack), other belt funnels on top pull from it as from a Depot; it pulses
  an observer that watches it, throws through open funnels, and a player with an Elytra on leaves gliding.
- **`chute_inv::insert(.., simulate: true)` answers for any container** (it said "nothing fits"): the items are put in inside a transaction that is then taken back. The arm uses it
  too. `packager_inv.rs` still works it out from saved data.
- **Recipes that reset an item** (`*_clear`) were in `content/` but not in the package, which is staged from `tools/content/*.py`: the 19 cloths, Requester, Gauge, Ticker and Link.
  Compare `content/` with `target/package/` after adding content.
- Seen in game (`native-fe2aeab-6fb688796a1c`, `-a90259e7a372`), no panics: the above except what follows, and a sale from the cloth to the package. An empty
  hand clearing the price and an Arm at a nearly full chest were played on `-611c66485b72`. Not seen: another player at a shop, the Clipboard's white box round a cloth after its last fix, an old shop's price carried over.

### Super Glue in the off hand, its sparks, and lava beside honey (2027-01-01)
- **Super Glue in the off hand glues every block you place** to the one you put it on (`rules/super_glue.rs` `on_place`, glue `super_glue::placed`), one use
  each. As in Create a block that isn't on what you look at is refused, and a Wrench or a placement helper keeps the glue out of it. Asked in `entity_place`,
  before the block is written; the glue is made at the end of the tick, when the block is there.
- **Glue sparks** (`fx::Shown::Glue`): the first corner picked, a block glued by the off hand, a block put on a glued side, and a Sticker's head when it
  arrives. Its squelch is heard then too, not as it starts.
- **Lava beside honey or chocolate turns to stone** (`machines/lava_contact.rs`, a part on the game's own lava): a source to obsidian, flowing lava to
  limestone or scoria. Water still does what it did.
- **Goggles on a Brass Tunnel** list what its group holds; the stack is in the block's update tag now.
- **The Potato Cannon's muzzle** throws two crumbs of the item and two puffs of air; **Sand Paper** on copper shows the scrape and wax-off sparks.
- A look that passes a plant starts just inside the next block, where the game gives a wrong side: `rules::beyond` says by which side it went in.
- Seen in game (`native-fe2aeab-2ff3e13f05b1`, `-0246e6e2564f`, `-653f1b56e705`): all of the above, lava flowing into honey by itself too. A second slab on a slab is
  refused with the glue, as by Create's own look. Not seen: a second player's view of the muzzle.
- Testing: a tunnel falls off a belt set by command without `casing=true`.

### Copycats drawn from their block's faces, and a Nixie Tube as a signal's lamps (2027-01-01)
- **A Copycat crops the faces of the block it copies** (`rules/copycat_faces.rs`, glue `machines/copycat_look.rs`): the API's `block_sprites` gives a block's faces,
  `quad_on` cuts them to a box, so a step or a panel has the pieces of Create's `CopycatModel`, with biome tint, holes and see-through glass. Bars are drawn
  as bars. Sides between two Copycats of one glass are left out (`skipRendering`), and connected textures join (`ct_blocks::pick` asked with what the
  Copycat sees around it: `joins_towards`, `shows_itself`).
- **A kept drawing doesn't follow its neighbours.** The server sends a Copycat that looks around itself again when a block beside it changes, corners
  included. Sending the same data again draws nothing anew: the tag has a count (`Beside`) for it.
- **Differences:** a whole block doesn't join its texture with a Copycat beside it (the game's mesher draws it); on a structure and in Ponder nothing is left
  out or joined; the bars' edges use the bars' own texture.
- **A Nixie Tube on a Train Signal** shows its lamps: a red bar lying, a white bar standing, or a yellow square (`rules/nixie_tube.rs` `signal_lamps`). The
  client reads the signal beside it, nothing is saved.
- **Smaller:** the boiler's needle eases to its value (`needle`), a satisfied gauge's bulb glows, a package off a Weighted Ejector tumbles, a named package
  shows its name. The game draws the name only of a mob it draws itself, so a named package is a trader with all parts hidden; its box is in the **off** hand,
  for the game draws what a trader has in the main one. Older packages are moved over in their first tick.
- Seen in game (`native-fe2aeab-1d0e521f07ee`, `-71d04696acae`, `-13fbf1b8bcd4`): panels and steps of stone bricks, grass, leaves, logs, bookshelf, barrel, magma, glass, stained glass,
  trapdoor, iron, copper and brass bars; walls of andesite casing and framed glass with a block taken out and put in; the same on a rope pulley at night
  beside a glowstone; a thrown package; a named package, picked up by hand; tubes on a red, a green and a trackless signal on all four faces, by day and night. The clockwork
  bearing and the gantry with the new light at night. Not seen: a yellow signal, a boiler's needle while it climbs, a Copycat changed by a second player, an
  elevator and coupled carriages at night.
- Testing: a rope pulley refuses without a word when its slime touches the motor or a second row of blocks hangs under the first. `/create train remove` wants the whole UUID
  (`h messages` has it in the click of `[Remove]` after `/create trains`).

### Light on moving structures, glowing parts, and see-through previews (2027-01-01)
- **A structure's blocks are lit where they are**, not by their controller (`rules/structure_light.rs`, glue `machines/structure_light.rs`). The draw wrapper
  (`compat::types::BlockEntityDraw`) follows its own pose (`stands_at`, `place`), so a new machine that draws with `contraption::draw_blocks` gets it for
  nothing. Anything else drawn away from its block calls `structure_light::light(host, draw, middle, 0)` under its pose (bogeys and couplings do).
- A structure the game turns by itself (`spin` and `keep`: a windmill, a plain bearing) is lit by the mean of eight places of each block's round, when it is
  drawn anew. A draw that met an unloaded chunk isn't kept (`keep_nothing`).
- The world's light is read once a tick for each block (`Read`, `Parsed::lights`), not once a frame.
  Roughly 0.4 ms a frame for a moving wall of 208 blocks (226 frames a second instead of 306 standing; the build before: 218 instead of 261).
- **Lamps on a structure** light its other blocks (`glow`, a small flood fill, once for a structure).
- **`draw.light` was a copy**: writing it did nothing, so a Blaze Burner's head and a gauge's bulb were as dark as their place. It is `light()` and `set_light()`
  now. `draw::draw_glow` stands for Create's additive glow (the engine has no additive blending): see-through, unshaded.
- **Placement previews** are the block's model at 0.85 scale with Create's breathing alpha (`cog_placement::Ghost`); a block its block entity draws keeps the
  white boxes (`schematic_hologram::look` says which).
- Seen in game (2027-01-01, `native-fe2aeab-444785864e72` and `-6cbdd67265a6`, at night): a turning bearing with and without a lantern aboard and with a
  glowstone placed beside it later; a piston pushing a column towards a glowstone; a minecart's beam (slime: planks alone stay behind) lit at the glowstone's
  end, and at its lantern's; a train with a lantern; Blaze Burner heads, a Display Link's pulse, a signal's red light and a satisfied gauge's bulb in the dark;
  the previews of a shaft, a cogwheel, a piston pole and a drill (boxes) by day and, but for the cogwheel, at night. Not seen: an elevator, coupled carriages,
  a structure at the edge of loaded ground.
- Testing: a bearing's and a piston's side has a value box in its middle, which takes the click: aim at a corner, or set `Assemble` to `1b` with
  `/data modify`. Agent Control refuses `mouse right up` while a screen is open, so a value board stays open there: `click-at X Y right` ends it. Counting
  frames needs a key press first (`inactivityFpsLimit` is 30 a second).

### Suggestions under address boxes, and the Postbox's flag (2027-01-01)
- **`rules/address_box.rs`** is Create's `DestinationSuggestions` on vanilla's `SuggestionsList`; **`machines/address_box.rs`** has the `AddressBox` a window
  keeps. A window with such a box makes one when it opens (`AddressBox::new(&Ask::…)`) and hands it the tick, the keys, the clicks and the wheel **before** its own
  code, and draws it last. Used by the Package Filter, Redstone Requester, Factory Gauge and Stock Keeper (addresses), and the Schedule (stations).
- **The offers come from the server** (`create:address_ask` with a number, `create:address_offer` with the same): clipboards in the 36 slots and those standing within
  32 blocks (`LevelRef::block_entities`), for a gauge first the address of the Frogport on its Packager (`getFrogAddress`). The Schedule gets all stations of the
  dimension with their network, and the client keeps the networks that have every other stop (`viable`).
- As in Create, a list put away by Escape or by leaving the box comes back with Tab or when the text changes.
- **The Postbox's flag** (`rules/postbox_flag.rs`) is saved as where it set off, from when, and which way; the client works out the angle.
- Seen in game (build `4a323558a62b`): all five windows with their lists (typing, arrows, Tab, wheel, click; the Stock Keeper's goes up), carried and standing
  clipboards, ticked entries left out, the gauge's Frogport first, the second stop limited to the first's network, the Clipboard hint with its tooltip, and the flag
  going up past its place, settling and coming down. Not seen: a second player's clipboard, a dedicated server.

### The schematic items' tools and windows, and Create's keys (2027-01-01)
- **Everything happens on the client now** (`schematic_client.rs`), as in Create: the click, the wheel and the keys answer at once, and the server is told
  (`rules::schematic_tools::Ask` on `create:schematic_tool`). `schematic.rs` writes it to the stack, prints, saves and keeps the `/schematic` commands. The
  old stand-ins (click to centre, sneak-click to turn, a third click that saves) are gone.
- **Schematic:** Create's tool belt (Position, Move XZ, Move Y, Rotate, Mirror, Print) with its tooltips, the hologram gliding from place to place
  (`rules/schematic_pose.rs`), the lit side, the mirror plane and the turning axis, and the window that takes a place, turn and mirror.
- **Schematic And Quill:** Ctrl for a block in the air, Ctrl and the wheel on a side, and the window for the name (discard, save, save and convert).
- **Keys** (`keys.rs`): registered with Horizon, so they are on Options > Controls under the mod's name. `keys::held` also works behind a screen.
  The agent tool can't press Alt: bind the key to a letter in the test instance first.
- **Toolbox menu: played at last**, with its key bound to H: link, unequip, deposit, a digit key, letting go of a box out of reach, the markers.
- **Wrench's radial menu** (`radial_wrench.rs`, `rules/radial_wrench.rs`): new. Create binds no key to it, nor do we.
- **The hologram is made of the real blocks** (`schematic_view.rs`, `rules/schematic_hologram.rs`): each by its model (`WorldPrimitives::block`), without the
  sides another block covers, mirrored by the mirrored state's model. What only a block entity draws (chests, signs, belts) is still a box in its map colour;
  `rules::look` lists those (the blocks whose blockstate models have no faces, in the game's and the staged package's assets).
- **Horizon's `block_state_model` takes the game's own state number, and the API can't give it:** `compat/client.rs::StateNumbers` counts it (states of the
  blocks before, plus the ordinal) and checks itself against the fluids' blocks, whose numbers the API does tell; if they differ everything is a box.
- **4096 quads a frame is all there is, and a batch over it is refused whole:** before this, a Schematic of some 680 visible blocks showed nothing at all, its
  outline included. `compat/client.rs` now draws what fits.
- **An outline's checkered sides are quads** (`rules/outliner.rs`): as models they wrote depth and hid what was behind them. Models are always drawn before
  lines and quads, whatever the render stage.
- **Cost:** 12,000 blocks of hologram in view is the most and the dearest: 80 frames a second against 306 without, on the owner's PC. Sides that face away aren't sent.
- **Played:** every tool, both windows, a mixed Schematic mirrored and turned against its print (the same), a 48x32x48 one, the Wrench menu on a Creative
  Motor (its speed stays), a log, a Sequenced Gearshift (two properties), a cogwheel and a chest; Schematicannon and Deployer clicked with a Schematic.
  Not played: Ctrl+V in the windows, two boxes in the Toolbox menu, a dedicated server, a second player.

### The schematic blocks' menus (2027-01-01)
- `schematic_screen.rs` (rules and glue): `create:schematic_table` and `create:schematicannon` are mod menus with Create's look, opened by any click,
  whatever is held (a sneaking Wrench picks the block up). The hopper-shaped menus, the sneaking click and the Wrench as play and pause are gone.
- The slots take what Create's take (`menu_input::Takes`), and the table has Create's 2 of them. A table that had something in the old slots 3 to 5
  loses it.
- Table: the wheel picks the file (with Shift five at a time), the confirm button writes it, the refresh button lists the folder again (it was listed four
  times a second before). Cannon: the lamps, the placement settings behind their button, Create's tooltips (Shift says more), the fuel bar's shots.
- Buttons are the menu's own clicks (`menu_button_click`), worked out on the cannon as it is then; only a file name goes over the mod's channel.
- `screen_kit::menu_click` is one click in any mod menu on a block's slots; the package port uses it too.
- Horizon can open only a mod's own folders (`open_folder`), so the table's folder button is off and says where the folder is.
- Beside a Creative Crate a paused or stopped cannon fires on, as in Create: its fuel is never above 0 there, and `tickPrinter` only holds a paused
  cannon that has fuel.
- Played on `native-fe2aeab-5f9b41f01663`: both screens opened with a block, the Quill, a Clipboard, the Wrench and an empty hand (sneaking too; a
  sneaking block is placed, a sneaking Wrench picks up, a spectator opens nothing); the slots refuse stone, take and give back by hand and with Shift;
  a file picked by the wheel and written; the cannon's play, pause and stop on gunpowder, its settings, list, fuel, missing item and crate; the cannon
  removed under an open screen; the Postbox's screen still refuses stone. Not played: the refresh button with a new file, two players at one block.
  Changed after playing: the table no longer says "Upload Finished!" in the chat as well.

### The Postbox's and Frogport's screen (2027-01-01)
- `package_port_screen.rs` (rules and glue): `PackagePortScreen`, a mod menu with Create's look for both blocks, whatever is in the hand (the Wrench too;
  a sneaking Wrench picks the block up). 18 slots that take packages only, the address (25 letters, its tooltip), the "send and receive" or "only send"
  switch and the target's icon when there is a target, and the confirm button. The edit goes to the server when the screen closes (`screen_closing`; a
  container's menu name is already gone by then, so the screen is known by its id).
- The old stand-ins are gone: the chest view, the Name Tag as address, taking packages out by sneaking. A Clipboard notes the port's address; Goggles can
  be put on a frog. The Postbox's door and the frog's mouth stand open while somebody looks in, and a frog goes on working meanwhile.
- A frog stirs when a package for it is four ticks away (`anticipate`), and the chain clinks as it hangs one on.
- **The first module that answers `block_entity_update_tag` is the only one heard** (`forward.rs`): a second module can't add to another's tag.
- `open_menu_with_input` and `compat/menu_input.rs` have no user any more.
- Played on `native-fe2aeab-b4a56b6e2646` (and two builds before it), no panics: both screens with and without a target, packages in and out, stone refused, typing (with the inventory key),
  Enter, Escape, the confirm button, the switch, the Clipboard, Goggles, the Name Tag, a sneaking Wrench, a package round the wheel from one frog to
  another, a hopper filling either block while its screen is open, the block broken under an open screen, adventure mode (the address stays), the
  mouth open and shut. **Not played:** two players looking in at once, a Postbox with a Station as its target.

### The Station is a Depot for a Schedule (2027-01-01)
- `StationBlockEntity.depotBehaviour`: the Station has a Depot's slots, which take a Schedule only. `depot.rs` runs both blocks (`is_depot`, `accepts`), so
  dropped items, belts, funnels, chutes, hoppers, fans, arms, Presses, Spouts and Deployers meet a Station as they meet a Depot. A click with anything
  but the Wrench takes the Schedule back, and opens the screen when there is none. An old save's `AutoSchedule` moves into the slot.
- A train gets the Schedule when it arrives, or when one is put in while it stands there (`rules::auto_schedule_due`), with the sound and sparks. The
  Schedule lies on the block as items lie on a Depot.
- The client now knows that the Threshold Switch, Requester, Stock Ticker, latches, lever, crank, bell, lectern, seats, Table Cloths, a Crafter's front, a
  Deployer's hand and a Cart Assembler's other rail take the click (`click.rs` `block_takes`, `state_takes`), so a held block no longer flashes there.
- Played on `native-fe2aeab-a7ee2e4ece9a`, no panics: stone and a Schedule dropped on it, the click, belt funnels both ways, hoppers above and below, a chute, an
  old save, breaking it; ten of the clicks with cobblestone in hand. **Not played:** a train taking the Schedule from the new slot, an arm or a belt bringing one.

**Whole layers, fluid levels, girders** (2027-01-01):
- `multi_place.rs`: a Fluid Tank or Item Vault clicked on the end of a wide one places the whole layer (`tryMultiPlace`), at the end of the tick, once
  the hand has paid for the block clicked. Not when sneaking, with a Wand of Symmetry in the hotbar, or with too few in hand.
- `fluid_levels.rs`: the fluid in Basins, Spouts, Item Drains and Fluid Tanks rises and falls as Create's does, worked out from the time since the last
  draw. A draw may be `keep()`ed only once the level has settled. Stacks float in a Basin's fluid. A tank on a structure has no easing
  (`BlockEntityDraw::carried`: two structures can share a place).
- The Cuckoo Clock's hands ease, and stay where they were when it stops.
- `girder.rs` reads its neighbours in full through `LevelHost::inner()` (the new API's level: state text, collision shape, saved data): Nixie Tubes,
  Placards, Display Boards, brackets, chutes and tracks hold a girder, and a torch or flower doesn't. A track only tells the girders beside it when a player places or breaks it.
- Played on `native-fe2aeab-6f41eed302ac`: layers (3 and 2 wide tanks, a vault's end, too few in hand, a taken cell, sneaking, creative), girders beside
  each of the blocks above, levels rising in a Spout, Item Drain and Basin and falling in a Basin, the clock's hands with and without power. Not seen:
  a Fluid Tank's level part of the way (it is full within a few ticks), a tank on a structure.

**Blocks line up with what is beside them, and the helper's batch** (2027-01-01): `mod/src/line_up.rs` with `rules/line_up.rs`.
- A placement hook can read its neighbours on this pin: `LevelHost::state_block` names a block, and the network's table knows the shaft ends
  (`Placing::of(event)`, then a rule). Only what needs a `Host`, a pipe's ends, waits for `place_block` (pump, valve, Hose Pulley).
- Bearings, Drill, Creative Motor, Hand Crank, Valve Handles, Press, Cuckoo Clocks, Hose and Rope Pulleys, both Water Wheels, Crushing Wheel, encased
  shafts and drives, Deployer, Saw, Piston, Fluid Valve, Pump, gantry parts and Encased Fan all follow Create's `getStateForPlacement`, sneaking too.
- A Deployer put over a depot, belt or basin faces down; before, it faced up.
- From `fix/helper-batch`: Fluid Tanks give off their fluid's light; the Basin gives back buckets and bottles; Sand Paper shows the item it polishes
  from the floor; mirror sparks and hand-tool animations go on behind an open screen.
- Seen on `native-fe2aeab-d9e81b21e4d9`: each block above beside a shaft or pipe and with nothing near (several sneaking too); a lava tank at light 12, a
  water one at 0; dough leaving the bucket, honey blocks the bottles; rose quartz on the paper. Not seen: a dedicated server's client, where the block
  shows by the look until the server answers; the sparks behind a screen (too dark to tell); a Basin with no room for its bottles.

**What used-up items leave behind, and the Encased Fan's rest** (2027-01-01): `Host::crafting_remainder` (the API's `item_crafting_remainder`).
- The Millstone, Crushing Wheels (once a stack, as in Create), Saw, Press, washing, haunting and a Deployer's target give back the input's bucket or bottle; a used-up
  item in a Deployer's hand leaves its own there. None of Create's own recipes in these machines takes such an item, so it only shows with a data pack's.
- A placed fan faces a chute on the side clicked or opposite, else lines up with a shaft beside it (`rules::fan::placement`, `fan.rs` `place_block`).
- The wind a player in the air hears: `rules::fan::Wind`, one elytra loop of the client's (`fx.rs` `howl`, started and faded by `train_sounds::sync_loop`).
- What is in the air no longer adds up fall distance.
- Seen on `native-fe2aeab-3ea400ff905b` with a test data pack: every machine above but haunting; the fan beside a shaft, sneaking, under a chute, and with nothing near;
  the loop starting once; a cow landing unhurt in the air where one beside it lost 8 health. Not seen: a player applying such an item by hand, the wind's loudness
  (the tests are muted).

**Create's own particles** (2027-01-01): `machines/fx.rs` with `rules/fx.rs`, `machines/crumbs.rs` with `rules/crumbs.rs`.
- Three particle types of the mod (`air`, `air_flow`, `rotation_indicator`), each moved by a `ParticleProvider`. A provider gets the particle and four numbers, never a
  host: what it needs from the world is put in statics by the client's tick.
- Steam jets and the stock blocks' waves don't face the camera, so they are models drawn in `world_primitives`, named by `tools/content/fx.py`.
- The server tells clients of a wave, a refused request and a full Backtank on the channel `create:fx`. The rings and the smoke of a kinetic block wait two ticks
  in `fx::QUEUE`.
- The machines' crumbs are made by each client from the update tags. What happens once (a press, a cut, a splash) is stamped with the game time, and a client shows
  a stamp once. Gauge dust and the Crushing Wheels' sparks come from `block_animate_tick`.
- Seen on `native-fe2aeab-42696d4c0cca` and the build before it: fan air (plain, over a campfire, over a soul campfire), Nozzles, chute air, a tank filling and
  full, engine and whistle steam, overstress smoke, rings with goggles on, the waves and the bulb; the crumbs of every machine above, a crafter's sparks and burst,
  the Speedometer's dust. Not seen: a requester refused, rings of a block placed by hand, a fan over lava or water, air stopped by a block, the Press over a Basin,
  a crafter's spark when it hands on, the rope at a Frogport, the Stressometer's dust.

**Comparators read Create's machines** (2026-12-27, played on `native-fe2aeab-63e9e44769d4`): `machines/comparator.rs`.
- Backtank, Basin (its nine inputs), Blaze Burner (and a lit one), Depot, Weighted Ejector (against its stack size), Fluid Tank (every block of it),
  Frogport, Postbox, Speedometer, Stressometer, Item Drain, Spout, Packager and Repackager; the numbers are in `rules/comparator.rs`.
- The hook that asks can't read a block entity: `compat::events::block_entity_tick` hands each machine to `comparator::observe` after its tick, which keeps
  the reading and tells the comparators when it changes. A new machine needs a line in `is_read` and in `reading`.
- Drills, Saws and the breakers on structures make the hit sound of the block at each stage (`util::hit_sound`; 10 for a stone block).
- **Seen:** each of them with set contents, a Speedometer from 0 to 256 RPM (0, 4, 7, 9, 12, 15), a burner fuelled by hand, a Depot fed by a hopper, a
  Drill on stone and on a log and one on a train. **Not seen:** a Stressometer, a Packager mid-package, a Saw's sound.

**Deployers click Create's own blocks with what they hold** (2026-12-27, played on `native-fe2aeab-689262f833e8` and `-c6368155725f`).
- **The fault:** Horizon's `player(uuid)` never answers a fake player, so every block that asked what the clicking hand holds took a Deployer's for empty: a
  Millstone or Basin was emptied by a Deployer holding a stick, and a dye did nothing to a Toolbox. `Adapter::find_player` asks the acting player too.
- **Create's rules for a `FakePlayer`** are in each block's click (`player.fake`): no sitting down, no Backtank put on, no Requester, Postbox or Frogport opened, an
  Item Hatch takes the click and does nothing. A value box is short-clicked from any point of its side (`value_box::fake_click`), so a Deployer sets filters,
  inverts brass diodes and turns Valve Handles; a Redstone Link gets one of its frequencies by the side clicked (`redstone_link::fake_slot`).
- **Played**, a Deployer above each: Toolbox (dyed, also waterlogged and while its screen is open), Millstone, Basin, Depot, Item Drain, Smart Fluid Pipe (a Filter
  item is used up and the old one comes back), Redstone Link, Blaze Burner (goggles, coal), Contraption Controls, Placard, Table Cloth, Nixie Tube,
  Copycat, Seat, Pulse Repeater, Valve Handle, Item Hatch, Desk Bell, Analog Lever, Redstone Requester, Postbox.
- **Punching** (played on `-4dd41aab9abf`) runs `BlockState.attack` for the blocks that have one: a note block sounds, a Dragon Egg hops away, redstone ore lights up,
  a Placard's item goes to the hand. With a tool or anything else in hand each stroke makes the block's hit sound.
- **With a Clipboard in hand** a using Deployer copies a block's settings and a punching one pastes them (`clipboard_values::PUNCHED`: Horizon has no
  fake player's left click on a block, so the paste is a right click with that flag up).
- Also played: from the side (Brass and Andesite Funnel, Redstone Link, Mechanical Crafter, a Smart Fluid Pipe on a wall) and from a moving train (Toolbox, Nixie Tube, Millstone, Seat).
- **Not played:** a Factory Gauge or a Brass Tunnel clicked by one. Other mods don't hear of a Deployer's left click (`LeftClickBlock`).
- **A click puts a placed Backtank on** (`BacktankBlock.useItemOn`: nothing on the chest, no block in hand), with its air, name and enchantments. It was missing.

**Outlines stay while a screen is open** (2026-12-27, played on `native-fe2aeab-6e43283f7ffa`).
- `Adapter::playing()` is false whenever a screen is open, and the outliner, the flying potatoes and the Haunted Bell's souls were thrown away on it. They ask
  `util::in_world` now (the potatoes and souls weren't looked at in the game).
- **A chassis shows the range being picked** while its board is open (`Message::Hover`, `look_outlines::pick_range`) and the real one again after Escape. Holding Ctrl for the
  whole group with the board open was not played.
- **Unbreaking counts on Sand Paper** used by hand (played: 0 of 4 uses wore a level 255 paper, 4 of 4 a plain one).

**Packages are entities** (2026-12-27, played on `native-fe2aeab-24a7cae6c14e` to `-623c07554717`).
- **What it is:** `create:package` (`content/data/create/horizon/entity_type/package.json`, staged from `tools/content/package.py`; `machines/package_entity.rs`,
  `rules/package_entity.rs`). A package dropped as an item becomes one the same tick, also those saved as items in old worlds. The box is in its main hand.
- **The type is made after the wandering trader:** the launcher only takes the templates snowball, cat, drowned, parrot, skeleton, villager,
  wandering_trader, wolf and zombie. Its goals are taken away on joining a level. It is kept a **baby** (again every 12000 ticks) because a grown one opens
  the trader's shop on a click. The game halves a baby's shadow, so the JSON's radius is twice Create's.
- **A client can't read another mob's hand** (`LivingRef::equipment` answers there for the local player only), so which box to draw goes out as a synced
  attachment (`create:package_look`) and the pose carries the size. `render_living_pre` draws the box and cancels the trader's model.
- **Clicks:** a client takes any item held at a trader for a trade and never tries the off hand, so the server puts the box in a free off hand itself.
  A middle click goes over the port's own channel (`create:pick_package`), because the game has no pick item for a mod's mob.
- **Played:** all sizes and a rare one drawn; stacks of three, the lowest taken away; pushing; restart and chunk unload; each hand, a lead, a name tag, middle click in
  creative and survival; setting down, throwing, punching, `/kill`, TNT, fire, lava, water, spawn eggs inside; Depot, Chute, Funnel, belt on and off its
  end, Ejector (thrown five blocks), Seat.
- **Not played:** a Funnel on a moving structure taking one, a throw into a Chute, a moving cart scooping one up, arrows, two players.

**Copycats behave like the block they copy** (2026-12-27, played on `native-fe2aeab-f92042c877f1` to `-eded778bae77`).
- **What follows the material** (`machines/copycat_props.rs`, `rules/copycat_material.rs`): light, sounds, digging time and tool, blast resistance, falls,
  slipperiness, crumbs, pick-block, an enchanting table's power, sails and fans. A new log or stairs lies as the Copycat beside it does.
- **Played:** glowstone and a redstone lamp on and off, by click, Wrench, structure and restart; dirt, stone, obsidian and wool dug with the right
  and the wrong tool, with their sounds; TNT between an obsidian and a dirt Copycat; hay and slime under a 12-block fall; packed ice; 22 bookshelf
  Copycats (level 30); 12 wool Panels as 12 sails, stone ones as none; a fan through iron bars and a grate, not through stone or planks.
- **Not played:** what a dragon or a wither may break, Efficiency, two players.
- **Clients aren't told of a light check** (`check_light`), and a block sent again in the same state is no change to them, so the chunk is sent again two
  ticks later when a Copycat's light is another (`relight`, `level_tick`). In the same tick it would still carry the old light.
- **Falls, sounds and friction** are asked with a level that can't read the block entity or the game's tables: `KEPT` holds the answers by side and
  position. `/data merge` on a Copycat changes them only at the next light question or chunk load; placing with data does at once.
- A Panel lying flat never softens a fall: it's lower than the 0.2 blocks vanilla looks down, so the block below counts. That is Create's.
- For test rigs: click a Windmill Bearing near a corner; the middle of its side is its value box.

**Depots on structures, and blocks that bounce** (2026-12-27, played on `native-fe2aeab-b363a77fb074` and `-ec40b40c6ce8`).
- **A Depot on a moving structure swaps with the hand** (`structure_click.rs` `depot`) and shows what lies on it. Played on a train: apples on, off
  and swapped for ingots; a diamond a drill mined; the item still there once set down. On a piston, seven ingots through an interface.
- **Clients see a carried Depot or Fluid Tank change** (`portable_interface_storage::shown`): the controller syncs only when what is drawn changes.
  The tank's level was not looked at in the game, nor was a Depot on a cart's structure.
- A drill's planks on a train go into its fuel and not onto the Depot. That is Create's: test with ore.
- **Sails, upright Stickers and taken seats bounce** (`rules/bounce.rs`, `bounce_restitution` in `parts.rs`), and a sail stops the fall from hurting.
  Played with a player and a pig. Dropped items don't bounce, since Horizon asks blocks only for players and mobs.

**Deployers hit, mine and feed** (2026-12-27, played on `native-fe2aeab-a29d04e39465` to `-3f91d3483576`).
- **A hit is the game's own player attack** (`NativeUseTarget::Attack`), so the sword's damage, Sharpness, Looting, Fire Aspect and wear count. What it
  kills drops nothing on the floor and no experience: `deployer_use::living_drops` keeps the drops, and the hand takes them on its next tick
  (`collect_kill`), because Horizon drops them only when the mob's own turn comes. Played: a blaze with Looting, pigs with and without Sharpness,
  a chicken, and a pig in front of a moving train (the porkchop went into its chest).
- **Never attack an item, an orb or an arrow with the fake player** (`rules::attackable`): the game throws out a player who does.
- **Mining has the tool's speed, Efficiency, Unbreaking and Fortune,** a fifth as fast as a standing player's: Create's fake player is never on the ground.
  An iron pickaxe takes stone in three strokes. An ore gives its experience, as in Create.
- **Food, drinks and potions feed the player in the cell** (`deployer_feed.rs`, table `rules/player_foods.rs` from
  `tools/content/_player_foods_gen.py`): hunger, saturation, effects, bowl or bottle back. Not given: a suspicious stew's and a custom potion's effects.
- Polishing with Sand Paper, by hand or Deployer, throws crumbs of the item.
- For test rigs: `data merge` of `Items` with an empty `components:{}` left Deployers acting as if the hand were empty (they mined and fed
  nothing). Leave the key out.

**Working blocks on trains, Deployers, explosions, `/create`** (2026-12-27, played on `native-fe2aeab-2240f5cbfa86` to `-c5c84ada9294`).
- **A carriage's blocks work** (`actor::tick_carriage`, called from `trains.rs` `work`): drills, saws, harvesters, ploughs, Deployers, funnels,
  Contacts and Rollers, with the carriage's own storage. Contraption Controls switch them, and a stalled actor holds the train. Played: each of
  them but the funnels and Contacts, and what a chest held was counted before and after.
- **Portable Storage Interfaces** link to a carriage and to a cart's structure. Played on a train; not on carts.
- **The Roller paves along the track** (`rules/trains/roller_paver.rs`, Create's `createHeightProfileForTracks`): it reads the graph, so curves and
  slopes are followed. Played: tunnel, fill and the curve; not slabs on a slope or the wide fill. Thirteen layers at three ticks each is Create's.
- **Deployers place and use items again.** Horizon makes no fake player whose name isn't a player's, and ours was called `[Create Deployer]`, so
  every use on a block had done nothing since `fe2aeab`; recipes and hand-written cases (belts, burners) hid it. The fake now stands two blocks
  back (`rules::clear_eyes`), or its body would be in the way of the block. Buckets fill and empty the one cell (`open_pipe::empty_bucket`), Flint and
  Steel lights it, a sheep's wool goes into the hand. Played: planks on air and on stone, bone meal, both buckets, fire, torch, hoe, seeds, minecart, log,
  button, snowball, shears, sideways and up. A boat isn't put down (its placer's body counts as in its way).
- **A moving Deployer's hand is saved when it changes** (`actor_tools::save_hand`), not only when the structure stops: a world closed on the way gave
  back what was placed. Played over a restart: 27 placed, 13 held, of 40.
- **Real explosions** (`util::explode`): the Mysterious Cuckoo Clock, a Fan Nozzle with over 256 entities, a train crash. All played. A blast with a
  mod's damage type hurts mobs but no players, so the clock's uses the plain one and the death message is vanilla's (`docs/horizon-requests.md` 10).
- **`/create` and `/c`** (`create_command.rs`): `trains`, `train remove|tp`, `glue`, `coupling`, `highlight`. The header says what is left out. Played.

**Water in blocks, placement helpers, and what breaks together** (2026-12-26/27, played on `native-fe2aeab-26fe39cc7d33` and `-720df610124b`).
- The 130 blocks that hold water in Create hold it here: placed into a source, by bucket, when they break, on belts along their whole
  length, and on structures that set down in water (`rules/waterlogging.rs`, `parts.rs` `with_water`). A wet Backtank takes no air.
- **Never declare `waterlogged` in a block's `state_properties`:** Horizon takes such a block for a lava source
  (`docs/horizon-requests.md`, 9). The blocks have it from their template, `minecraft:waxed_copper_grate` (`WET_GLASS` in
  `tools/gen_content.py`).
- A block clicked with its own item puts the next one beside it or at the end of its line, and shows where, for every block Create has
  a helper for (`rules/placement_helpers.rs`, `machines/placement_helpers.rs`, `cog_placement.rs`). Seen: the previews of the Drill, the
  Metal Ladder and the Steam Engine's shaft. Not seen: the Metal Girder's.
- A sneaking Wrench takes a whole belt down, and turns or picks up a piston's head. A piston, its head or one of its poles that a player
  breaks takes the arm with it (`rules::piston::broken_with`); the Wrench takes the one block, as in Create.
- A Chain Conveyor couldn't be clicked at all, nor the far part of an open sliding door: the server refuses a click more than a block
  from a block's centre. Their outlines end there now (Create moves the point instead, `BigOutlines`); what is walked into hasn't changed.

**Copying settings, two filter slots, chassis groups** (2026-12-26, played on `native-fe2aeab-4292f74564bd`; the groups and mud on `native-fe2aeab-340211193e44`).
- `rules/clipboard_values.rs` and `machines/clipboard_values.rs`: a Clipboard copies every box, option, filter, diode and link of a block
  (right click) and pastes what the other block has too (left click), under Create's own keys in `copied_values`. The boxes leave a
  Clipboard's click alone. A List, Attribute or Package Filter is paid for in Survival. A placed Clipboard gives its entries.
  A new box needs a line in `clipboard_values::key`.
- The Basin's recipe filter and the Contraption Controls' slot are value boxes now (`Slot::Basin`, `Slot::Controls`).
- Ctrl sets the range of all joined chassis, shows their boxes and outlines what they take (`rules/chassis.rs` `group`); the server is told of
  Ctrl by `Message::Ctrl`.
- Mud never mixed: Minecraft renamed `convertable_to_mud`. `tools/check_tags.py` now checks the tags of Minecraft's that recipes name.

**Standing, turning and what drops** (2026-12-26, played on `native-fe2aeab-3e9e0d387181`).
- `rules/standing.rs` answers `canSurvive`, `updateShape` and `getStateForPlacement` for the attached blocks, funnels, harvesters and ploughs, cogs,
  crushing wheels, basins, nozzles and gantry carriages; `machines/standing.rs` only reads the level for it, on both sides, so the client
  shows no ghost of a refused block. The clicked face comes first in the order of looking directions, as in Minecraft.
- **Wrench:** kinetic blocks turn about the clicked side (`rules/wrench.rs` `turned`) and only where the turned block may stand.
- **What a block holds when the level itself breaks it** (support gone, piston, water, `setblock ... destroy`): Horizon doesn't ask `loot_drops` then, only
  `block_drops`. `removed::block_drops` gives the item its pages, contents, air or settings and drops brackets, copycat materials and
  controllers. A new block whose item carries data needs a line in `removed::item_components`.
- A Factory Gauge cuts its connections and drops its spare panels however it is removed.

**Entities in schematics** (2026-12-26, played on `native-fe2aeab-6047ca6083dc`, straight, turned and mirrored).
- `rules/schematic_entities.rs`: the Schematic and Quill saves item frames, armor stands, paintings and glue (cropped to the box, as Create's
  `create:super_glue` entity, so files go both ways); they turn and mirror with the schematic; a Schematicannon prints them after the
  blocks. A frame's item and what a stand wears must be in the containers exactly (damage, enchantments and potion; other data is left off),
  glue wears a Super Glue by one, a painting can't be paid for and is skipped (as in Create). `/schematic print` places them all.
- Glue is a box in the level (`super_glue::put`), everything else is summoned (`schematic_world::place_entity`).
- A live entity's data (`Host::entity_nbt`) doesn't name its kind: ask `entity_kind`.
- The cannon's settings stay on its item: its block entity is gone when `loot_drops` runs, so they are remembered each tick (`SETTINGS`).
- A click with a Clipboard goes to the Schematicannon, Schematic Table and Create's doors first (`click::block_goes_first`).

**Material List** (2026-12-26, played on `native-fe2aeab-d1334b31d7a5` and `39e2b79a4ef9`).
- A Book, Written Book or Clipboard in the Schematicannon's third slot becomes a Material List in the fourth, one a second. `rules/material_checklist.rs`
  writes the pages, `schematic_cannon::tick_paper` times them, the glue counts what the containers beside the cannon hold. Its control screen
  (sneak-click) shows the progress and what lies in the slots.
- A printed clipboard is saved with English names made from the ids, and shown in the reader's language (`material_checklist::localised`).
- **Stock Ticker:** opened with a clipboard that has items on it, the screen orders those items (Create's schematic list mode, `Open::wanted`), more than
  nine kinds too, and closes once sent.
- **Settings on the item:** a broken cannon keeps its replace mode and switches (`create:schematicannon_options`). A newly placed one skips
  missing blocks, as Create's does.
- **Not seen:** the warning for unloaded ground, and a seated mob as the keeper with a clipboard (a Blaze Burner was used).

**Factory Gauge** (2026-12-26, played on `native-fe2aeab-2e6eba8d5e67` and `-a8b7339bf0f2`).
- It has Create's screens: choosing the item (`FactoryPanelSetItemScreen`), the recipe and restocker settings, and the value board for the
  amount. `rules/gauge_screen.rs`, `gauge_box.rs` and `factory_gauge_geometry.rs` decide; `machines/gauge_screen.rs`, `gauge_connect.rs`
  (connecting and moving, with the outlines) and `factory_gauge.rs` apply. `/gauge` still works.
- Played from end to end: four ingredients connected to a piston panel, crafting switched on, the order packed by the Packager with its
  crafting pattern, and that package unpacked by a Packager into nine Mechanical Crafters, which made the piston. Also a restocker, moving
  a panel, a Redstone Link, the Wrench on an arrow and sneaking on a panel.
- The clicked panel is found by the eye ray against the panels' boxes, then what the gauge hangs on; the events carry no hit point.
- Not seen: a Display Link on a gauge, the outline of a network from a tuned item, two players on one panel.

**Creative Worldshaper** (2026-12-26, played on `native-fe2aeab-27732ff7aa2e`; the block's place in the screen was moved after it).
- It has Create's screen, sizes per dimension, patterns, the Flatten tool, block states and block entity data (`create:safe_nbt` only), and
  works from the off hand. `rules/worldshaper.rs` decides, `machines/worldshaper.rs` applies with the level's next tick.

**Wand of Symmetry and the bells** (2026-12-26, played on `native-fe2aeab-800e52abba04`).
- The wand has Create's screen (`machines/symmetry_screen.rs`), mirror models, sparks, obstruction check, tool wear and drops. The mirror
  in the screen is an item model (`assets/create/items/symmetry_mirror/*`) with a `transformation`, drawn with `DrawContext::item_model`.
- The Haunted Bell's pulse is Create's (`machines/soul_pulse.rs`, rules `soul_pulse.rs`): the server sends a place and a distance, each client
  finds the spots. The souls are one-quad models (`models/block/soul/*`, from `tools/content/bell.py`) that name Create's particle
  pictures, because a mod's particle always faces the camera. Not seen: a haunted bell on a moving structure.
- A peculiar bell turns haunted when soul fire comes under it later (`bell::update_shape`, asked from `parts.rs`).

**Held tools, the Potato Cannon and two enchantments** (2026-12-26, played on `native-fe2aeab-f96bd9393eef` and `-77905d4c6a14`).
- The Extendo Grip, Potato Cannon, Wand of Symmetry, Worldshaper and Linked Controller are drawn with Create's moving parts
  (`rules/held_item.rs`, `machines/held_tools.rs`, item models of type `minecraft:special`). Seen in the first person, right hand
  only. Not seen: third person, left-handed, on the ground.
- Create's potato projectile is an entity type of the mod's own (`data/create/horizon/entity_type/potato_projectile.json`), flown by
  `machines/potato_projectile.rs`; the snowball stand-in is gone.
- The Extendo Grip's reach is two attribute modifiers now, not a changed base (an old build's base is put back), and hits, blocks placed
  and an off-hand grip wear it. An item with `minecraft:max_damage` also needs `minecraft:damage: 0`, or the game takes it for
  unbreakable: all four of Create's tools were.
- Capacity and Potato Recovery exist and come from the enchanting table. **Their entries in vanilla's enchantment tags must stay
  `"required": false`**: the game reads those tags once before it knows a mod's enchantments, and a missing entry drops the whole tag,
  which empties the enchanting table.
- The stacks the modules read never had their enchantments, book author or container contents (`compat/types.rs`), so an Attribute
  Filter's "is enchanted", "has enchantment", "renamed", book and shulker attributes never matched. Fixed with a test; not tried in game.

**`/station` (2026-12-25, played, `native-fe2aeab-760312722ac5`):** `/station disassemble` did nothing, because it went through the rule
for the screen's packet, which only acts in assembly mode. It sets the train down now, and every command says what it did or why not.

**Played as a guest** on a local dedicated server (`native-fe2aeab-b6bceee29de2`, 2026-12-24, survival, not an operator,
`allow-flight` off), beside beta6 with the same script. Riding, walking, jumping and the piston work: the position is steady
for 40 seconds. Three problems, the same in beta6, all because the server doesn't know the structure is there:

- **Flying kick, default settings:** a guest standing still in the air on a structure, as at the centre of a turning platform,
  is kicked after 4 seconds ("Flying is not enabled on this server"). One the platform carries around is not (40 seconds).
- **Flying kick, `[anticheat] enabled = false`:** anyone riding the turning platform is kicked after 4 seconds.
- **The anticheat, on by default,** drops the ground claim of a guest being carried, about once a second in its log and the
  operators' chat, so the server's `OnGround` stays 0 and the fall adds up: riding a piston down 5 blocks at 64 RPM hurt 2.
  With the anticheat off the ground flag holds and the ride down doesn't hurt.

`allow-flight=true` stops the flying kick (played: 35 seconds riding and 20 standing at the centre, with the anticheat on and off).
It doesn't stop the damage on the way down. The API has no call for these: `docs/horizon-requests.md`, 7.

**The launcher must be 0.2.82 or newer.** Older launchers fail the game patch's crate (`horizon_patched`) with
E0603 on `TryIntoApi` (fixed in horizon-rust/horizon#18509; the report this session filed, #21119, was a false alarm
from launcher 0.2.71 and is closed). With launcher 0.2.108 the mod built on `f1bb66f` on 2026-11-24, patch applied, and
`v0.1.0-test3` (mod 0.1.2) was published. test3 fails to install (`unexpected package path: src/.../trains/README.md`: the packager takes only `.rs` and `.toml` under `src/`), so `v0.1.0-test4` (mod 0.1.3, 2026-11-25) replaces it, with the trains notes moved to `docs/`. There is no signed `sdk-f1bb66f...` release, so `horizon-mod build` is run on a copy of `target/package/` inside `horizon-latest/target/` with `.horizon/sdk/api` a junction to the checkout (it builds against the game checkout, no uses table). test1 and test2 are marked as no longer installing.
- **Parts:** 607 block Parts, 181 block entity Parts and 655 ItemParts.
- **Hooks:** 70 of the 75 old hooks are wired through `mod/src/compat`.
- **Old game calls:** 3 of 148 still return a neutral value (`block_states`, `data`, `held`), and no module calls
  them. `fluid_tanks` on a shared host can't see vanilla or other-mod tanks (`MIGRATION.md`).

**Play-test 2026-12-08 (`create-new`, the build of `01ef5e4` plus the fixes below):**
- **Works:** Blaze Burner heads, fuel clicks and blaze sounds; the flame under a basin scrolls; the Lit Blaze Burner's
  smoke, lava and crackle; block entity client ticks (cog hum); minecart contraptions (assemble, ride, set down);
  station binding, the Station and Assembly screens; Train Casing makes a bogey at offset 0; Super Glue (two clicks,
  then `Applying Glue...`, outline dust); `/station assemble` with a glued bogey + Railway Casing + Train Controls
  column ("Train assembled: 1 carriage"); Encased Fan flow particles (dark and orange specks over a campfire).
- **Fixed, waiting for the next build:**
  - The carriage anchor, both bogeys and the Peculiar and Haunted Bells had **no block entity**: `tools/block_entities.txt`
    was dumped before they gave one, so an assembled train drew nothing (its blocks left the world, `TrainPresent: 1b`)
    and the bells' swing (`54db4f6`) never drew. `tools/native_build.ps1` now reruns `tools/dump_block_entities.sh`
    (through Git Bash: PowerShell's `bash` is WSL's) before `gen_parts.py`.
  - A placed bogey drew only its plate: bogeys now have a block entity that draws the frame and wheels at rest
    (`train_draw::submit_ponder_bogey`, no longer Ponder-only), as Create's `BogeyBlockEntityRenderer` does.
  - Subtitles showed raw keys (`create.subtitle.slime_added`, `create.subtitle.cogs`): `tools/content/subtitles.py`
    names the 54 that no module did, from `AllSoundEvents`.
  - The plain Blaze Burner sent no particles and no crackle (`flame` stayed at 50 while the Lit one's lava rose): its
    client tick read `blaze` through `block_states().property`, which may fail on a client; it now falls back to the
    state's text, which the drawing reads and which works. Unverified until the build.
  - `/createdebug` (counters of the particle path, the compat gaps hit) and `/createdebug be X Y Z` (a mod block
    entity's slots, data slots and data as the server holds them; `data get block` shows only the data).
- **Verified on the rebuild** (block entity dump in the build): the burner's particles, fuel-burst flames and
  crackle; subtitles ("Cogwheels rumble", "Blaze breathes", "Peculiar Bell tolls", "Bogey wheels rumble"); the
  assembled train draws, is driven from its controls and departs a station; placed bogeys draw frame and wheels; the
  Peculiar Bell draws and swings; about 116 fps. The fan's dark specks over a campfire are right (smoking).
  The anchor block left by the train assembled on the old build, at (-7,203,20), has no block entity (orphan).
- **Depot and Press:** a Depot under a Press, both placed now, takes a right-clicked stack, the Press locks it and
  makes iron sheets into the output slots; an empty hand takes all of it back; a hopper fills a Depot. The rig at
  (10,200,-10) whose Press came from an older build (`Mode: 0`, `Since: 0L`, never `Running`) refused every put-down,
  even onto a re-placed Depot, and the ingots were gone; a fresh Press there fixed it. The cause in the old Press is
  not found. A refused put-down now gives the stack back (`depot::right_click`) instead of losing it (in build
  `native-f1bb66f-04c00f92ae24`; put-down and take-back re-checked there, the refusal itself could not be
  reproduced once the old Press was gone). `/createdebug be X Y Z` works in that build (it lists the slots).
- **Smoke pass of the 11-26 fixes** (build `native-f1bb66f-04c00f92ae24`): a Mechanical Arm places (no panic) and
  moves ingots depot to depot; a seat seats you (an invisible armor stand); honey bucket pickup; a backtank broken with
  a pickaxe drops with its air (`create:backtank_air 500`; by hand it drops nothing, `requires_tool`); Tree Fertilizer
  grows a tree and is used up; off-hand sand paper polishes rose quartz; copper shingles weather to oxidized; a smart
  fluid pipe takes a lava bucket as its filter without placing lava; a package leaves a Packager into an extracting
  funnel as an item; the List Filter screen draws with Create's textures. FPS fell to about 30 with 2016 dust and 409
  campfire smoke particles alive at once (steam heard 431 times): worth a look.
- **Fixed after the smoke pass** (build `native-f1bb66f-a2127a9b1c0f`):
  - The Wand of Symmetry mirrored only Create's blocks: `ItemPart::on_block_placed_by` fires for Create's items only.
    `Hooks::entity_place` (every block a player places) now queues the copies for any other block
    (`compat::world::entity_place` → `symmetry_wand::placed_other`). Played: oak planks at (33,201,-16) got their
    copy at (33,201,-18) across the plane mirror at z -17; planks placed there on the old build have none.
  - A stack put on a Depot shook while it slid to the centre (also reported 12-02). The client drew the lerp of each
    update's `PrevPos` → `Pos`, and an update lands partway through a client tick, so the item jumped a step ahead and
    back each tick. The server now stamps `HeldItem.Ticked` (the tick that moved it) and the client draws the slide's
    curve from that point (`depot::slide`), a tick behind as before; the turn follows the same clock. In game the
    stamp arrives (`Ticked: 95218L` mid-slide); whether the shake is gone is for a player's eye.
- **Not bugs:** "No structure attached to Bogey 1" was glue that never formed (see the glue note below). The flame
  draws only with a block above, as in Create.
- **Open:**
  - **Glue's second click: fixed 2026-12-25.** The held button repeats every four ticks and the repeat picked a new first
    corner. The glue counts one press on a block as one click now (`util::held_click`); played with the button held.
  - Frames fell to about 10 fps with the fan and glue outlines running (`dust` particles: 95,000 in 22 minutes).
  - The Chain Conveyor package loop: played 2026-12-25, see "Known bugs" below.

**Played in game on the nightly (`create-new`):**
- **Processing:** the Press making iron sheets on a Depot, the Millstone making flour, and the Mixer making
  andesite alloy in a Basin.
- **Item handling:** hoppers and chutes into Depots.
- **Goggles:** the overlay, with real text.
- **Wrench:** rotation, and sneak pickup.
- **Placement helpers:** a block clicked with its own item puts the next one beside it or at the end of the line, and the spot
  is shown (every block Create has one for).
- **Collision on moving structures:** you ride rope pulleys, pistons, bearings, windmills and elevators, and mobs and
  items get pushed and carried.
- **Speed:** frames are about 7 ms (140 fps).

**Waiting to be played:** riders moving with a structure when it snaps to the grid (`28f890a`). The test list is on
the Port Board row `collision-disassembly-shift`.

**Fixed after the 2026-11-22 smoke test (`target/smoke/smoke-1122.md`), not yet re-tested in game:** the Press not
pressing Depot stacks (`aed018f`: my `6827498` write order undid slot writes), invisible moving structures (`020cea5`:
the draw cache was keyed on the compat revision, always 0), shafts rolled against motors and gearboxes (`83f73f6`), the
Toolbox view bouncing items (`8659866`), the stock network seeing 0 links (`ae10b15`), the lava fan destroying items on a
failed lookup (`cc09448`). The mod's `eprintln!` warnings don't reach `latest.log`.

**Known bugs:** see the Port Board.
- A Depot under a running Press twice lost its whole stack: no longer reproduces (2026-12-25, `native-fe2aeab-18d6a012cef1`).
  64 ingots taken off and put back 40 times at 256 RPM, and 320 fed by a hopper: every item accounted for each time.
- Packages looping on the first Chain Conveyor wheel: does not reproduce (2026-12-25). Two wheels 8 blocks apart, two
  Frogports placed by `setblock` (both attached by themselves): packages went both ways, at 16 and 128 RPM, into the right frog.

**Overnight 2026-11-20/21** (all type-checked and unit-tested; **none of it built or played yet**):
- **Compat:** `carried_stack`/`carried_items` (Clipboard pages, package addresses, wand), SNBT block entity reads and
  writes, fluid insert/extract, `use_as_player` (Deployer), screen blur, `fluid_tanks` for mod tanks, the Toolbox
  menu (a generic 9x4 chest view then; Create's own screen since 2026-12-26).
- **Vanilla recipes through `recipe_for`:** fan smoking and blasting, the crafter, shapeless mixing, press compacting,
  saw stonecutting, the blueprint, attribute filters. The baked tables are gone.
- **Package logistics part 2, all of it:** Stock Link, Stock Ticker (`/stock`), Redstone Requester (`/requester`),
  Item Hatch, Factory Gauge (`/gauge`), 19 Table Cloths and the Shopping List; packager arrivals
  fulfil promises.
- **Contraptions:** the Mechanical Roller (value-box filter and mode, three paving modes), seat riders carried and put
  back on set-down, the piston restarts its actors on reversal, bells, campfire smoke, dispensers and droppers as
  actors (their vanilla sound ids were written from memory: check them).
- **Neighbour events:** about 20 blocks read redstone on `neighbor_changed` (`mod/src/signals.rs`,
  `rules/signals.rs`) with a 20-tick heartbeat; diodes, observers and the display link still poll, on purpose.
- **Chain Conveyor:** Frogports jump to the opposite chain when a wheel reverses.

**Left:**
- play-testing everything above (test plans are in the merge commits' agents' notes and on the board rows);
- trains: the rules are merged in three parts (`rules/trains/`) and the glue in three: part 1 (`a1e4d19`, track), part 2 (`4c953e7`,
  station, signal, observer, bogeys, Train Casing, schedule item). **Part 3 (merged `d46b3b5`, unplayed; a moving carriage sends only its
  pose, `d4a15f4`; seats on a carriage carry riders, `ab1473a`):** assembly and
  disassembly at the station, `Railways::tick` from the level tick, trains saved in the level attachment `create:trains`, each carriage
  drawn by an anchor block entity in an invisible block that follows it (`create:carriage_anchor`, why in `docs/trains.md`),
  bogeys with turning wheels, carriages solid (`solid::Sample::Oriented`), driving with W/S/A/D/Space/Sneak (a click on `create:controls` or
  `/train drive`), the station's schedule slot and `/train`. To check in game: assemble a two-bogey carriage with Train Controls on a
  straight station track (`/station assembly`, Train Casing on the track, Super Glue, `/station assemble`), watch the carriage appear on
  the next tick, `/train drive`, drive, `/train info`, stop at a station and `/station disassemble`, save and reload with a train standing
  still and one moving, ride a slope or a curve (pose and bogey angles), a Schedule in the station slot, and the frame time with a long
  train (the anchor's update tag carries the structure every other tick while moving). **Part 4 (merged `85f95cb`, unplayed):** carriage cargo and fuel (`train_cargo.rs`), mobs seated on carriage seats as conductors, handing a Schedule to one or to a Blaze Burner (`train_riders.rs`), the Train Doors opening at a station by its door control (`train_doors.rs`, `/station doors`); Display Link sources and `/train relocate` (merged before it). **Part 5 (client visuals, merged, unplayed):** the edge point overlays on the track (held item and placed), the station's flag and assembly spots, picking a point on a curve with the cursor (`create:curve_click`), a Wrench click on a carriage starting a relocation with its preview line and "Can relocate to here" message, and the Train Hat on seated conductors (`train_overlay.rs`, `train_hat.rs`). The test lists are in `docs/trains.md` ("Glue part 4", "Glue part 5"). Left for later: `docs/trains.md`'s "Next".
  Catnip's `intersect_ranged` and `intersect_sphere` are reconstructed, unverified (see its README);
- merged 2026-11-23, unplayed: Deployer schematic printing on structures (`fc27597`), Factory Gauge links to
  Redstone and Display Links (`42abf2c`), structure clicks cancelled on the client, real reach, saved disabled
  actors and elevator floor choice (`22f24bd`); a chest, barrel or shulker box on a structure opens a chest view of
  its slots (`0c1b52c`);
- Ponder: bearings, glue, belt items, pulleys, deployers, arms and particles animate (0d8653f). Then: `modifyBlockEntityNBT`
  (the `put*`/`writeEnum`/`saveOptional` calls become an `nbt` op the player merges into the drawn block entity, so
  every renderer that reads the key Create saves shows it), `setFilterData`, Harvester/Roller `setAnimatedSpeed`,
  `flapFunnel` (and the flap `createItemOnBelt` ends with), `incrementBlockBreakingProgress` (crack texture over the
  block, ten calls break it, with crumbs), fluid particles (honey, chocolate), item entity discards, and the particle
  constants now follow Horizon's ports of the vanilla classes. Then (unplayed): fluid in Fluid Tanks
  (`rules/ponder_fluid.rs`; the tank blocks come from the scene's structure file, `ponder_assets.tank_data`),
  `modifyBlock` that reads the old state (an `update` op `ponder_assets.expand_properties` resolves against the
  structure), `toggleControls`, the filter and scroll input boxes (read from the Ponder library's bytecode:
  `tools` has no disassembler, the constants are in `highlight_box`), nixie text, the postbox flag, the controls'
  `Disabled`, a press's item particles, the display link's bulb pulse and the fluid pipe's `getAxisState`;
  `propagatePipeChange` is counted as having nothing to draw (the pipes' flow isn't drawn). `python -m unittest
  tools/test_ponder.py` checks the generator's pure parts. Then (unplayed, skips 560 to 426): the Mechanical Crafters
  run in the replay (`rules/ponder_crafter.rs` drives `crafter_grid` tick by tick; `ponder/crafters.rs` is the glue;
  inventory puts, `setCraftingResult`, `connectCrafterInvs`, `checkCompletedRecipe`, `ejectWholeGrid`, covers, redstone
  from toggled neighbours; results go to a Depot or Belt as scene items, ejects drop as item entities; the crafter
  renderer counts from the scene tick), Display Board text and dye (parts worded from the client's language at draw time),
  a basin's `VisualizedItems` (`rules/basin_output.rs`) and a depot's `HeldItem`, Brass Tunnel mode and filters (filter
  items drawn by the value box renderer from the state it is given), fluid in Item Drains, Spouts and Basins
  (`ponder_fluid::Vessel`), and `chaseBoundingBoxOutline` (drawn at its final box, the chase not animated). Then
  (unplayed, skips 426 to 268): the generator runs `break`, `continue` and `return` (helpers hand back values, so
  `getTunnelFilterVec` and friends resolve), `null`, hex literals, `LinkedList`/`List.of`/`Couple`/`Collections.reverse`,
  a Direction's `getAxis`/`getOpposite`/`getClockWise`/`getNormal`, `FactoryPanelPosition`, `PackageStyles.getDefaultBox`
  and `AllFluids.X.get().getFluidType().getBucket` (so the hose pulley's water loops, the vault, crafter and tunnel
  loops, the package belt items and the smart pipe's bucket filter now replay; the `continue` in the arm scene is now
  honoured), `changeSignalState` (`State` by name: the signal's indicator reads it), `animateBogey` (an `animate` row
  of kind `bogey`: `rules/ponder_bogey.rs` turns the scripted distance into the wheels' angle and `train_draw.rs`'s
  `submit_ponder_bogey` draws frame and wheels for a scene's bogey blocks, as `BogeyBlockEntityRenderer` does),
  `startProcessingBasin`, redstone wires set to power 15; counted as having nothing to draw: the Fluid Valve's
  `onSpeedChanged(0)`, `removeShadow`, `debug`, and `modifyEntities(ItemEntity.class, e -> { if (e.getY() < 1) ... })`
  (items the scene's own machines drop; the player makes none). **Skips 61 to 5 (unplayed):** `ponder_storyboards.py`
  (invoke: `python tools/ponder_storyboards.py <create-java-src> <create-1.21.1-6.0.10.jar>`; `PONDER_DEBUG=1` prints the
  source text of every call it can't replay) now replays: `animateTrainStation` (`ForceFlag`, which a virtual station reads
  as `trainPresent`; the structure's `TargetTrack`/`TargetDirection` come through `ponder_assets.station_data` as a
  `stations` row; `archive.rs` writes the track's shape, `assembling` and the flag's chase into `ponder::STATION`, and
  `train_overlay.rs draw_station` has a scene mode that reads those instead of the world: the flag and the station marker on
  the track draw, the chase is `rules/ponder_station.rs`, replayed from a log of what the flag wanted so scrubbing is exact.
  Not drawn in a scene: the assembling spots (they need a scan of the scene's track)), `conductorBlaze` (`TrainHat`, which
  `burner.rs` already draws), `glueBlockOnto` (a `show` that merges onto the section, as `showSectionAndMerge`, from the
  Ponder library's `DisplayWorldSectionInstruction`), `configureStabilization` (a `stabilize` row: the section's blocks keep
  their orientation and slide as the anchor goes round, `rules/ponder_stabilize.rs`; exact for a turn about one axis, which
  is all the Bearing scene does), the `for` over `FluidPipeBlock.PROPERTY_BY_DIRECTION.values()`, water wheel materials
  (`applyMaterialIfValid` writes `Material`; both wheels draw the model of that wood, `rules/wheel_material.rs`, with one
  generated model per vanilla wood and wheel from `tools/wheel_woods.py` in `build_content.py`; clicking a wheel with planks
  still doesn't set it in the game), the millstone's input (a `grind` row, from the item going in to its going out: one item
  particle a tick on the ring of `MillstoneBlockEntity.spawnParticles`, `rules/ponder_grind.rs`, while the millstone turns; it
  draws no item in Create either), the ejector's `activateDeferred` (`LaunchedAt`, the lid from `rules::scene_lid`), the hose
  pulley's `fill` (its `Tank` data; nothing in Create or here draws it, the pump's later drain is scripted by the scene), table
  cloth items and shops (`Items`, `RequestData`, `Facing`; the shop shows its goods). Counted as nothing to draw: the three
  Factory Gauge panel edits (a scene doesn't replay them yet; the gauge itself draws its item, bulb and count since 2026-12-26). **Still skipped (5
  `modifyBlockEntity`, all in `package_frogport`):** `FrogportBlockEntity.startAnimation(box, true)` twice (the port's frog
  aims its tongue from the real world's chain conveyor, `chain_conveyor::exact_location`, and a scene has no conveyor), the
  chain conveyor's `boxTransfer` twice (packages riding the chain are in-memory runtime state the structure file's data is
  not loaded into) and the packager's `heldBox = EMPTY`. **Entities (skips 268 to 61, unplayed):** parrots, minecarts, `hideElement` and the
  `createEntity`/`modifyEntity` leftovers all replay now. The generator (`special()`, `create_mob()`) emits `birb`,
  `birb_pose`, `birb_conductor`, `cart`, `mob`, `mob_data`, `entity_move`, `entity_turn`, `entity_hide`, `poi`, `item_motion`
  and `item_set` rows (the chain conveyor scene's own `ChainConveyorParrotElement` becomes a plain `birb`);
  `rules/ponder_entities.rs` holds the timelines (a linear `Track` for `moveParrot`/`moveCart`/`rotateParrot`, the 10 and
  15 tick `Fade`, a parrot's head easing toward the point of interest, `Thrown` items whose velocity or stack a scene
  changes, the minecart's boxes) with tests, and `archive.rs`'s `frame()` replays the rows into `Frame::creatures`.
  **How they draw:** the new API's `Scene` takes `entities` and a clock (`SceneEntity`, `GuiEntity::Kind { kind, data }`,
  `SceneClock`), but the old `Host::draw_scene` takes blocks only, so `HudBatch::scene_entities` / `scene_clock` carry them
  and `compat/client.rs hud_scene` takes them into the next scene. Parrots, the sheep and the blaze draw as the real
  living entities of their type (vanilla renderer and layers); a parrot's pose is its saved data (`OnGround` unless
  `FlappyPose`) and its yaw/pitch; `DancePose` needs a jukebox a scene entity can't have, so the head sways instead;
  `FaceCursorPose` has no cursor and faces the camera. **A minecart is not a living entity**, so `SceneEntity` can't
  draw it: it draws as boxes (`cart_boxes`, from the vanilla model's floor and walls, plus a chest or furnace body) by
  the scene's proxy block entity (`render.rs store_cart`/`draw_cart`), as item entities already do. **The conductor
  birb's Train Hat:** the hat layer (`machines/train_hat.rs`) looks entities up by id, and a scene entity has none, so a
  conductor is made with `minecraft:scale` 1.003 (`ponder_entities::CONDUCTOR_SCALE`) and `wears()` accepts that scale.
  To check in game: the Belt, Fan, Roller, Cart Assembler, Train, Track and Deployer scenes (a parrot's eyes follow the
  point of interest; the head easing rate `CHASE`, the camera-facing yaw sign, and whether a made-for-drawing parrot
  stands (`OnGround`) or flaps are guesses; the scale-attribute data and the conductor hat showing on the scene parrot;
  whether the scene entity animates with the clock I pass (tick of the scene, id 1); the cart's box sizes and
  orientation (long side along x at yaw 0, `rotateCart`'s sign), and the vertical position of a parrot made with
  `topOf`). A parrot (or cart) parked far below the scene (`moveCart(.., (0, -100, 4), 0)`) is out of sight. Not ported:
  the chain conveyor parrot hanging under the chain with a wrench, `rotateParrot`'s x and z, `FaceCursorPose` following
  the real cursor, the sheep's walking animation;
- minecart contraptions (blocked: nothing can draw a structure on a vanilla minecart);
- merged 2026-11-23, unplayed: clicking levers, doors, trapdoors, gates, seats, Deployers and Controls on a moving
  structure (`006778e`); items carrying frequencies and orders, the gauge click picking the panel, arrows, `/gauge move`
  (`01b5a40`); Mixer brewing (`507bcfc`; the brewing recipe JSON field names are a guess), pumps and pipes joining
  other mods' tank block entities (`b67432a`; cauldrons stay unconnected, as in Create 6.0.10);
- the Boiler's particle flood (Port Board `boiler-particles`): needs an in-game look first.

Testers got Create's art in the release files up to `v0.1.0-beta3`. Since then the package carries none: `[[jar]]` in
the manifest has the launcher layer `assets/create` from the tester's own Create jar, downloaded from Modrinth by its
exact hash the first time (horizon docs: reference/manifest.md, "Original Java jar layers").

## Sounds

2026-11-26, branch `worktree-agent-ae8a0a0f278ce93c2` (type-checked and unit-tested only, **not built or heard in game**).
Create's `sounds.json` and `.ogg` files were already staged, but 51 of the 79 events (68 entries plus 11 `_compounded_` layers) were never played. Now:
- **One helper for every `create:` sound:** `util::create_sound(host, "mixing", at, volume, pitch)` and `create_sound_at(..,
  pos, ..)`. The rule is `rules/sound_entries.rs` (`ENTRIES`, `plays`): a wrapped entry (`playExisting`) plays its main event
  and every `<name>_compounded_<i>` layer, each at the layer's configured volume and pitch times the caller's; a custom entry
  is one event; the mixer group comes from the entry's category. The trains' own calls (`track*`, `train*`, `steam_engine_whistle`) use it too
  now (2026-11-30).
- **Ambient hum:** `rules/soundscape.rs` (pitch groups, which blocks report, nearest/loudest volume, mean position, cadence)
  and `machines/soundscape.rs` (client glue: `block_entity_client_tick` of every kinetic block entity reports, `client_tick_post`
  runs the scapes, `ClientHost::play_local_sound` plays; loops are faded and restarted, see the module's notes). The crushing
  wheel controller and the millstone send `Busy` in their update tags for it.
- **What to listen for:** a running cogwheel or gearbox rumbles (`cogs`) and a running machine (press, mixer, saw, belts, ...)
  hums (minecart-inside loop); both get louder with more machines near, quieter with distance, cut off past 16 blocks. A
  Millstone with grain, or a crushing wheel with an item, clatters (`crushing_1/2/3`). Wrench: a click on a block that turns
  makes `wrench_rotate`, sneak pick-up `wrench_remove`. Press, depot slide/plop, funnel flap, crafter click/craft, Mixer (every
  tick at the bottom, every other tick below 65 RPM), Saw (wood or stone), hand crank, Sticker and chassis slime, bearing/piston/
  gantry/pulley/elevator assemble and disassemble (bearings and pistons ring twice, as Create does), controls and elevator
  floor clicks, Schematicannon launch and finish, steam whistle chiff, engine stroke hiss, backtank low/empty (deny + steam),
  cardboard sword bonk, Worldshaper zap, copper diving gear equip, postbox flag, clipboard check/erase (`/clipboard check|uncheck|toggle`).
- **Not done (and why):** the whole `train`, `train2`, `train3`, `whistle_train*` family are done below, apart from the arrival
  sounds' `RESONATE` game event. `blaze_munch`, `frogport_open/close`, `sanding_long`, the standing bells' own sounds and
  `scroll_value` on the value board are done in "Leftovers 2026-12-02" below.

### Train sounds (2026-11-30, branch `worktree-agent-a6693d0b09fd85aea`; type-checked and unit-tested only, **not heard in game**)

`rules/trains/sounds.rs` (`CarriageSounds`, `ArrivalSoundQueue`, the honk, with tests) and `machines/train_sounds.rs` (glue). What plays:
- **Client, every carriage anchor tick:** the rolling loops `train`, `train2`, `train3` (speed, distance and approach factors; one carriage
  per train owns the loops; `train3` takes over when the camera rides the carriage), `steam` puffs from the leading carriage and the hiss when
  a train stops, via `ClientHost::play_local_sound` loops that are faded every tick and restarted when their pitch or place moves.
- **Honk:** left control while driving a train sends `create:train_honk`; the server finds the first steam whistle (`determineHonk`) and tells
  the players near it; the client plays `whistle_train_manual(_low)` as a loop with `_end` sounds at 19 and 5 ticks left.
- **Arrival (server):** `Navigation.announceArrival` walks the carriages' bells, note blocks and steam whistles (`whistle_train`,
  `whistle_train_low`, vanilla bell, note blocks, Haunted Bell) two ticks a step, on the neutral group at 5x volume, main event only, as Create
  does (so not through `create_sound`). `docs/trains.md` glue part 7 has what to listen for and the approximations.
- **Anchors carry `Index`** (the carriage's place in its train) so the client knows the leading carriage.

## Play-test fixes 2026-11-30: items and world

Branch `worktree-agent-a3e3d5a62f060ad5d` (type-checked and unit-tested only, **not built or played**). What to re-check in game:
- **Tree Fertilizer, Wand of Symmetry (first click):** both never ran on a plain right click on a vanilla block. `compat/items.rs
  use_on` only forwarded a click to the old `use_item_on` hook when the player was sneaking, and a block of ours was the only other
  way in, so a sapling, grass or stone never reached them. It now forwards every click on a block that is not `create:`
  (`rules::click::item_use_reaches_old_hook`). Check: fertilizer on an oak sapling grows the tree and is used up; wand on a block sets
  a plane (action bar), then placing and breaking copies across it. Other items that act on vanilla blocks (filters, Sand Paper on a
  vanilla block, the wrench's sneak) reach their hooks the same way now.
- **Honey and Chocolate buckets:** `tools/content/fluids.py` had `bucket: false` in the fluids' `world` object, so Horizon gave the
  fluid no bucket id and an empty bucket could not scoop the source. It is `true` now, which makes `create:honey_bucket` and
  `create:chocolate_bucket` itself (the explicit item entries are gone; only their item definitions stay). Check: scoop both sources,
  pour them, and that neither bucket is listed twice or missing from the creative tab. The committed `content/` copies of the fluid and
  item files are old-loader leftovers and were left alone (the build regenerates them).
- **Copper shingles and tiles weather, wax and scrape** (`machines/copper_weathering.rs`, `rules/copper_weathering.rs`): a `random_tick`
  Part hook (added to `parts.rs`) steps an unwaxed block one stage with vanilla's chance (0.0569 per tick that hits it, neighbours
  within 4 count, vanilla copper included); the unwaxed non-oxidised blocks declare `random_ticks`. Honeycomb waxes, an axe scrapes
  or takes the wax off. Check: `gamerule randomTickSpeed 3000` turns a lone shingle exposed within about a second or two, slabs and stairs
  keep their `type`/`facing`; a waxed one stays; the axe works (not while sneaking, and takes no wear).
- **Sand Paper with the paper in the off hand:** `take_items` can't take from the off hand and fails in the player's own turn, so
  the item in the other hand was never taken. The take and the polished item are owed to `level_tick_post` now (also when the
  take is refused in the hook). Check both hands, a stack of 2, and the floor item.
- **Smart Fluid Pipe with a lava bucket:** a cancelled `right_click_block` answers PASS, which Horizon sends on to the bucket's own
  use. `lib.rs` now answers Consume for every cancel of ours. Check: a bucket on the filter slot sets the filter and places nothing. The
  slot is small (`SmartPipeFilterSlot`): a click beside it places the fluid, as Create does. If the filter still isn't set, the
  value box's hit test is next.
- **Display Link Speedometer to Nixie Tubes:** not found by reading. The text ("16 RPM", two characters to a tube) is right (new test);
  "0 0" is the tube showing redstone, so the text never arrived. Check the link has its source (right-click it once), then watch
  `/data get block` on a tube for `CustomText`.
- **Schematicannon "0 / 0":** Create resets both counters in `resetPrinter` too (its screen shows a bar only). The chat summary now keeps
  the totals of the last print (`LastPlaced`, `LastTotal`).
- **Crushing recipes for other mods' metals** keep Create's `neoforge:not(tag_empty)` guard (`crushed_osmium.py`), which Horizon
  honours, so the 27 recipes no longer log `invalid ingredient` on the first crushing lookup. Check the log is quiet and that a tag with
  members brings the recipe back.

## Building and testing

- **Build:** `powershell -File tools/native_build.ps1`. It stages the package (checked against the user's Create jar;
  the art itself comes from the `[[jar]]` layer at run time), builds against the nightly and installs into the `create-new` instance.
  - It took 5 minutes on 2026-12-24 with Rust and the SDK in place (20 to 25 before); a first build takes longer. It writes `target\native-build.exit`, and the
    launcher's log is `%APPDATA%\horizon-launcher\native\build.log`.
  - The old home-built developer version and SDK (`developer-6888…`, a local `horizon-sdk` folder rebuilt by
    `tools/dev_horizon_build.ps1`) are a fallback through `-Version` and `-Sdk`.
  - `-Instance <name>` picks the instance; the default, `create-new`, is the main machine's.
- **Check:** `bash tools/check_module.sh all` runs the rules tests (the oracle's parity tests included) and the whole
  mod's glue tests against a Horizon checkout at the pin (`fe2aeab`): see "Where things are" for how it's found. It
  takes about 20 seconds when warm; the first run compiles the mod API (several minutes).
- **Lock file:** `mod/Cargo.lock` is committed. Remake it with the launcher's `native-lock`, then
  `python tools/pin_lock.py`.
- **Game patches:** none. A `[[native.mixin]]` row in `mod/horizon-mod.toml` would make each build fit one exact Nightly again.
- **Launch for testing:** use the horizon MCP `play` tool on your test instance (`create-new` on the main machine)
  with control on, then `game_wait_ready`. Without the MCP: `horizon-launcher play --instance <name>` with
  `--arg --control-socket --arg <file>`, and drive it with the build's `horizon-ctl`.
  The user often plays in the same window. Before driving the player, count down in chat (`tellraw`, 5 seconds), and
  say in chat when they can move again.

## Where things are

The tools find what they need the same way on every machine. Paths on the main machine (leanwrldd's) are in the last
column; elsewhere, put a checkout beside the repository or set the variable.

| What | How the tools find it | On the main machine |
|---|---|---|
| This project | — (`origin`: `github.com/leanwrldd/Create-Horizon`; branches in `AGENTS.md`) | `C:\Projects\Create-Horizon` |
| Horizon source at the pin (`fe2aeab`, read-only) | a `horizon-latest` folder in any folder above the repository, else `$HORIZON_LATEST`, else `~/Claude/Projects/horizon-latest`; or the script's argument. Any checkout or worktree at the pin will do. | `C:\Users\latif\Claude\Projects\horizon-fe2aeab` (set `HORIZON_LATEST` to it; `horizon-latest` is older) |
| `cargo-horizon-mod` (for `check_content.py`) | `horizon-latest/target/debug`, else PATH (`cargo install --locked --path crates/cargo-horizon-mod` in the pin's checkout, as CI does) | the checkout's debug build |
| Create's jar (models, textures, lang; never committed) | `stage_package.py`'s argument, else `$CREATE_JAR`, else the launcher's `horizon-mods\create-resources\create-1.21.1-6.0.10.jar`. Modrinth, sha512 in `mod/horizon-mod.toml` `[[jar]]` and in CI's `CREATE_JAR_SHA512`. | `%APPDATA%\horizon\horizon-mods\create-resources\` |
| Create's Java source (sparse, `mc1.21.1/dev`) | the generators' argument | `C:\Users\latif\Claude\Projects\create-java-src` |
| Ola's port (MIT, design ideas; uses Parts) | — | `C:\Users\latif\Claude\Projects\create-horizon-ola` |
| Delete228's port (MIT, reference) | — | `C:\Users\latif\Claude\Projects\create-horizon-ref` |
| Launcher (not on PATH) | `native_build.ps1` | `%LOCALAPPDATA%\Programs\Horizon Launcher\horizon-launcher.exe` |
| Test instance | `native_build.ps1 -Instance` | `%APPDATA%\horizon\instances\create-new` (log: `logs\latest.log`) |
| Play-test screenshots (not committed) | — | `target/smoke/` |
| Port Board (task list; rows in its database) | — | `https://claude.ai/artifact/YGFoFYxhHFMELsUzYxt35D` |

## Rules

- **Never build or test in an instance that holds real worlds.** On the main machine that is `horizon` (the user's
  worlds and Delete228's `create` mod) and `create-dev`; use `create-new` there, and a disposable instance elsewhere.
- **Don't quit or kill a game you didn't launch,** and don't native-build into an instance the user is playing in.
- **Commits** are authored by the person running the agent, with no Co-Authored-By or other AI attribution lines
  (`AGENTS.md`, "Commits").
- **Long jobs** (10 minutes or more) run in a visible PowerShell window. Don't poll them; the user reports back.
- **No unprompted browser or preview checks.**
- **Create's art is never committed or packaged.** The `[[jar]]` layer supplies it from the player's own jar; the
  package carries only what the port changes or derives (see `mod/NOTICE.md`).
- **Thin glue:** every decision, number and table goes in `mod/src/kinetics/src/rules/` with unit tests. Glue only
  reads the world, calls the rules and applies the result.
- **Agents:** Sonnet on medium effort, each in its own worktree (`.claude/worktrees/<name>`). In-game tests go to an
  agent, with the chat countdown.

## Merging an agent's branch

An agent's branch goes through a pull request into `develop`, like any other work branch: see `AGENTS.md`
("Branches" and "Pull requests"), which also lists the regeneration and checks to run before opening it. After the
merge, update the Port Board rows (writes pinned with `if_version`), then remove the worktree and branch.

Don't run `tools/gen_content.py` over all of `content/`. The script has moved on to a `properties` shape format that
the committed files don't use yet, so a full run rewrites about 110 files that have never been tried in game. Edit
single files instead, and keep the script in step.

## Play-test fixes 2026-11-30: arm, seats, backtank

Type-checked and unit-tested only; re-check in game:

- **Mechanical Arm placement panic** (`compat: no host at registration time`): `events::block_entity` runs with `Adapter::None` (a client's
  placement prediction has no host). `Adapter::level` and the other world reads now answer nothing when there is no host
  (`host_opt`), and the arm leaves its `SyncTime` out of the first data when the time reads 0. Place an arm in survival and creative; `latest.log` has no "panicked".
- **Seats never seated**: Horizon's `Game::seat` refuses a `minecraft:marker` as a vehicle (`Marker.couldAcceptPassenger`), so `/ride` failed.
  The seat entity is now a `minecraft:armor_stand` with `Marker`, `Invisible`, `NoGravity`, `Silent`, `Invulnerable`
  (`rules::seat::SEAT_ENTITY`). Mobs sit by themselves on a free Seat they step on since 2026-12-25 (`seat::step_on`, played with villagers
  and an iron golem). Re-check: empty-hand click sits, sneak gets off, mobs and structure seats (carriage, contraption set-down)
  still work, the rider's height is unchanged, and no armor stand is visible or can be hit.
- **Broken backtank dropped nothing**: the backtank blocks have `item: false`, so the content generator wrote no loot table. Added
  `LOOT` in `tools/content/backtank.py` and the two tables. Air comes back through `loot_drops`, which now also uses the air the tank's
  tick last remembered (the block entity may be gone by then). Re-check: survival break with a pickaxe returns the item with its air bar;
  creative drops nothing (the game's loot hook doesn't hear creative breaks, as in Create); the wrench pickup and the sneak-click still equip it.
- **Rider shifted 0.26 on a piston stop**: not a bug. Create disassembles a piston at once on speed 0 and
  `moveCollidedEntitiesOnDisassembly` carries the rider by the distance the blocks snap (test added in `rules/solid.rs`).

## Next steps

0. Known since beta4:
   - In Ponder scenes, shafts, cogwheels, gearboxes, belts and the Hose Pulley didn't draw. Fixed; shafts, cogwheels, gearboxes
     and motors seen right in game on 2026-12-22 (`native-11cd443-a31c989d7a7f`). Two causes. A block the scene draws itself stood in the scene as `minecraft:barrier`, and Horizon
     asks only the parts of a scene block's own state to draw its block entity; the stand-in is now a belt state (empty
     model) marked in its data (`ponder/render.rs`, `PROXY`, `is_stand_in`). And scene states were looked up in
     `Host::block_states()`, which the compatibility layer answers with nothing, so every block had its default state;
     they are now named as `/setblock` does (`create:shaft[axis=x]`). A machine in a moving section also draws its own
     parts. That build then showed belts and tank fluids as noise: Horizon's terrain models and fluid boxes name a layer of
     the world's textures, and a scene is drawn with the GUI's atlas. In a scene (`BlockEntityDraw::in_scene`) a belt is
     now its plain model (it doesn't scroll, isn't dyed, and an andesite casing looks brass) and a fluid a box of its still
     sprite. Pipes also had no arms (`fluid_pipe_attachments::scene_rims` works them out from the scene's blocks) and the
     Hose Pulley's hose never moved (`hose_pulley::scene_offset`). These four were seen right
     in game (`native-11cd443-899fa57d18c8`). Turning parts of a block that slides or turns with its section circled the place
     it came from: the game spins finished geometry about a pivot in the block's own cell, so the pivot now follows the
     section (`rules/ponder_pose.rs`); seen right in game (`native-11cd443-0ac8b34aed1b`).
   - The schematic hologram drew grey cubes for the same reason (`Host::block_states()` is empty): fixed in #20, seen right in game.
   - Planks clicked on a Water Wheel, small or large, change its wood (`large_water_wheel::apply_material`), and the small one
     now sends its `Material` to clients. Seen in game on 2026-12-22 (`native-11cd443-21f50a5d8c65`): both wheels, the large
     one through a structure block; the wood is kept over a restart.
   - A block that takes a click with a block item (planks, casings) showed one fewer in a survival player's hand until the
     inventory was next sent: the client predicted the item placed. `machines/click_client.rs` answers the click on the
     client (`rules::click::block_takes`). Seen right with planks and with casings on a shaft, cogwheel, pipe and belt.
     A new block that takes a block item needs a line in that rule. The Bracket, Depot, Placard and value boxes
     (`value_box::box_at`) were added on 2026-12-25 and seen right (`native-fe2aeab-d58376125fe0`, `760312722ac5`); the
     Packager and copycats have their line but weren't played. The Creative Crate has Create's filter slot now.
   - The Hand Crank's wind-up and run-down and the Sand Paper's first-person pose (#14) were seen right in game on the beta5 build
     (`native-11cd443-29c5e6ee75b9`).
   - The `create-new` test instance had a leftover resource pack, `resourcepacks/create_rs-assets`, from the old
     first-start-download experiment, turned on in `options.txt`; it shadows the package and the jar. Keep it off.
     The local branch `feat/first-start-download` is superseded by `[[jar]]`.
1. A native build of `main`, then a broad smoke test: launch, `latest.log` free of panics, frame time.
2. Play-test the overnight work: the Clipboard, the Toolbox menu, fluids (pump, basin, tank), the fan and mixer with
   vanilla recipes, a Stock Ticker order end to end, seat riders, the Roller, redstone on gearshifts and funnels.
3. Play-test the rider shift (`collision-disassembly-shift`), plus the gantry and moving stairs.
4. The Depot under the Press and the Chain Conveyor, with the repro notes above.
5. Trains, part by part.

## Play-test fixes 2026-11-30: logistics

From the play test on about `83aaba9`. Checked against Create 6.0.10 source; type-checked and unit-tested only, not played.

- **Belt into a vanilla chest, tunnel beside a chest (not changed):** Create does neither. `BeltInventory.resolveEnding` and `BeltTunnelBlock.hasValidOutput` ask for a `DirectBeltInputBehaviour`, which only Create's own block entities have, so a belt ending at a chest ejects onto it and a tunnel stays `straight`. Put a funnel or chute between. Re-check only that the belt ejects (not deletes) the item.
- **Plain extracting funnel on a chest (not changed):** `FunnelBlockEntity.activateExtractor` drops the item entity 0.25 in front and 0.45 down (`rules::output_of`), as seen. Only a funnel on top of a belt (a belt funnel, extracting) puts items on the belt.
- **Package vanished after packager to funnel (fixed, unconfirmed cause):** `util::spawn_item` lost the stack when the summon refused its item compound (package components); it now falls back to a plain summon then `set_item_entity`. `funnel::extract` puts the stack back when the drop fails and `push_to_belt` no longer ignores a refused put-back. Re-check: packager (facing east) with a chest behind, redstone toggled, extracting funnel east, then a depot: the package must lie in front of the funnel or on the depot. If it still vanishes, read `latest.log` and `data get block` on the packager right after the toggle.
- **Brass Funnel value box (fixed, partly):** the frame was drawn only under the crosshair; every box of the face looked at now gets a dim frame (`ValueBox.passive`). A test shows the filter box is under the crosshair for a ray at the open face. Re-check: look at the open face (the side `facing` points to), aim at the upper flap.
- **Belts carrying players (changed, inconclusive):** `belt_carry::cells_touched` also looks at the blocks the 0.6 wide box reaches beside the feet (a slope's next block is one up or down). Re-check in survival: flat belt end to end, then a slope up and down at 16 and 64 RPM.

## Belt input audit 2026-11-30: who takes items from belts, chutes, funnels, ejectors, tunnels

Checked against every `DirectBeltInputBehaviour` in Create 6.0.10; type-checked and unit-tested only, not played. Rules: `rules/belt_input.rs`; the one entry point is `belt::can_insert_from_side` / `belt::handle_insertion` (every giver calls it), a block joins it with `belt::register_input` in its `hooks()`.

- **Millstone** now takes from belts, chutes, funnels, ejectors and tunnels on any side (Create's plain `new DirectBeltInputBehaviour(this)`): milling-recipe items only, into the one input slot, topped up to 64. Re-check: belt ending at a millstone with wheat, a belt tunnel beside one turning to a window, a belt over a full millstone holding the item at the end.
- **Crushing Wheel Controller** takes from a belt end on top (facing down) or moving along its facing; one batch into an empty controller. Its results now go to a belt/depot/basin one cell out and down when one is there (`controller_output_cell`), staying put while that refuses (Create never throws them out then); with nothing there they are thrown out as before. Re-check: belt into two turning wheels, belt under the wheels carrying the crushed items away.
- **Mechanical Crafter and Drill have no behaviour in Create** (the crafter only reads one for its output, the drill for the cobble generator), so a belt at them still ejects or blocks, as Create. Crafter output into belts already went through the shared entry point.
- Not changed, differs from Create: the upright-only Saw (Create takes belt input on any facing and any side but the bottom; a horizontal saw would hold the item unprocessed), and the Controller refusing stacks onto a half-filled slot 0 (Create puts the overflow in slot 1 and deletes it).

## Minecart contraptions

Ported: `CartAssemblerBlock` / `CartAssemblerBlockEntity` / `CartAssemblerBlockItem` / `CartAssembleRailType`
(`machines/cart_assembler.rs`, `rules/cart_assembler.rs`), `ControllerRailBlock` (`machines/controller_rail.rs`,
`rules/controller_rail.rs`), `MinecartAnchorBlock`, `MountedContraption`, `MinecartContraptionItem` and the
`OrientedContraptionEntity` behaviour (`machines/minecart_contraption.rs` assembly, items, set-down;
`machines/minecart_run.rs` the server's tick; `machines/minecart_view.rs` the client's drawing, heading and pose). Content in
`tools/content/cart_assembler.py`. Mostly played on 2026-12-25: see the list at the end of this section.

How it works: Horizon has no mod entity, so the structure is stored in two attachments (`create:cart_contraption`,
server; `create:cart_contraption_view`, synced, with the collision shapes in its palette) on an inert chicken (the carrier)
that rides the cart. The client reads the synced attachment every 5 ticks, works out the heading from the carrier's movement
(`rules::cart_assembler::Heading`) and draws the blocks in `render_living_pre` of the carrier, cancelling the chicken. The server
runs `minecart_run::tick` from the carrier's `entity_tick_post` (the same `Heading`). Assembly reuses
`rules::contraption::search`, `capture`, `remove_from_world` and `place_in_world`; the assembler's own cell becomes a
`create:minecart_anchor` in the structure and is never placed. Disassembly turns the structure by `initialYaw - assemblerYaw`.
The engine's tables key a cart's structure by `minecart_contraption::key_of(carrier id)` (a position no block has).

Second round (this branch): solid collision, actors and storage, `ROTATE_PAUSED` and stalling, coupling through a
contraption, the mode value box, Controller Rail comparator, furnace cart.
- **Solid**: `minecart_run` and `minecart_view` report `Sample::Oriented` (the train carriage's sample) to `solid::registry`
  (`Server` / `Client`) under the carrier's key every tick, on the client before the local player's pass. Mobs and items: `solid::server::level_tick` as for any controller (the cart
  and carrier are left out: `minecart_contraption::own_entities`). The local player: `client::player_tick_post`.
  Shapes: `shapes::fill` before the first store; they ride in the synced palette.
- **Actors / storage**: `actor::tick(.., Pose::Oriented, Carrier::Minecart, Structure::Other)`; chests, barrels and vaults share storage
  through `portable_interface_storage` as on the other controllers; seats carry riders through `seat::carry`. Changes the actors make are
  written back into the carrier's attachments (`Runtime::persist`) when `engine::live` is replaced.
- **`ROTATE_PAUSED`**: `rules::actors_tick(mode, rotating)`; stalling: `rules::Stall` sets the cart's velocity to zero and restores it.
- **Coupling**: a second `create:cart_assembler` in the search with a cart on it (`secondary_assembler_has_cart`) becomes a second anchor,
  `coupling::couple` couples the carts (no item), `Heading::step_coupled` follows the pair; disassembly needs the partner on a disassembling
  assembler (`cart_assembler::cart_on_disassembler`) and `coupling::decouple`s. The coupling item was already ported (`machines/coupling.rs`).
- **Mode box**: `Slot::CartAssembler` in `rules/value_box.rs`, `CART_ASSEMBLER` in `rules/value_box_blocks.rs`; saved as `ScrollValue`
  (an earlier `Mode` key is still read); its lang keys are looked up at run time (`ClientHost::translate`).
- **Controller Rail**: comparator reads `power` (`has_analog_output` / `analog_output`).
- **Furnace cart**: `rules::FurnaceFuel` + `actor::take_one` take coal and charcoal from the structure's storage and
  `rules::furnace_push` pushes the cart's velocity. Horizon can't write a minecart's NBT, so `Fuel`, `PushX` and `PushZ` are not set.

- **Clicks** (`structure_click.rs`, 2026-12-25): a seat, chest, lever, trapdoor, Deployer or Contraption Controls on a cart's
  structure takes a click as on any other structure. `saved_structure` reads the data from the cart (`minecart_run::saved`) and
  `minecart_run::replace` puts the changed structure back. A use with an entity under the crosshair is heard by
  `interaction_key_mapping_triggered`, since the hidden carrier sits in the structure's bottom cell.
- **Loading**: `minecart_contraption::entity_join_level` switches the entity tick on when a carrier loads. (It was a poll on
  `player_tick`, which the game tells on both sides: depending on the tick count it only ever ran on the client, and a loaded
  cart's structure then stood still, not solid on the server and deaf to clicks.)
- **Couplings** are saved by entity uuid and found again after a restart, for coupled carts with and without a structure.

Not ported, and why: a chest cart's own chest joined to the structure's storage (no handle on a cart's inventory), Portable
Storage Interfaces holding a cart's structure, dispenser and Deployer pick-up, the structure's block animations.

Played on 2026-12-25 (`create-new`, builds up to `native-fe2aeab-980bdcc68a44`), all as Create:
- the assembler's item, rail swap, Wrench turn and sneak pick-up in survival; the mode box, Rotate and Rotation Locked;
- assembly, set-down, pick-up by Wrench and placing back in survival; reload while standing, coupled and riding;
- a Harvester with a chest on a plain cart, a chest cart and a furnace cart (one coal taken, 0.19 blocks a tick);
- two coupled carts with one structure over two assemblers, standing and moving;
- a player on a Seat of a moving cart, also through a restart; a chest, a lever and a trapdoor clicked on the cart.

A structure turns towards where its cart goes, from the assembler's own way (west or north, the other way with
`backwards`): on a short straight track a tool on its side can end up on the other side. That is Create's rule, not a bug.

Not checked yet: a drill that stalls its cart, `ROTATE_PAUSED` in a curve, a cow or an item carried, a comparator on the
Controller Rail.

## Leftovers 2026-12-01: display link, progress, saw input, controller, funnel box

Type-checked and unit-tested only, **not built or played**.
- **Display Link to Nixie Tubes: solved and played on 2026-12-26.** The screen's check mark closed it without sending its settings (only
  Escape did), so the link never got a source. The Schedule, Station and Filter screens had the same fault. The tubes' letters were
  unreadable too: Horizon draws text from both sides, so a glyph and its mirrored back copy lay over each other
  (`nixie_tube::seen_from_front` picks one).
- **Saw belt input:** any facing, any side but down (`belt_input::saw_takes_from`: `SawBlockEntity` has the plain behaviour and its item capability refuses `DOWN`). A sideways saw takes one item and holds it unprocessed, as Create. A chute or funnel above an upright saw no longer hands it items through the belt entry (an item moving down); items still fall on it and the blade's scan takes them. Played on 2026-12-26: a belt into an upright saw, which takes one log at a time and hands it to a depot behind. Not yet: a sideways saw, a funnel, a tunnel, a chute.
- **Crushing Wheel Controller refusing a half-filled slot 0 is Create's rule** (`ProcessingInventory.isItemValid` is `slot == 0 && isEmpty()`, so there is no overflow into slot 1 and nothing is lost either way). Only the comment and tests changed.
- **Brass Funnel value box:** offsets, turns and active sides match `FunnelFilterSlotPositioning` for all four facings (new test). Nothing wrong was found there; if no frame shows in game, find out whether `host.raycast` is None on the funnel or `hit.side` is not the facing (`value_box_draw::looked_at`) before touching the transform.
- `tools/progress.py` counts dyed lists by their white member, leaves out `fake_track` and the two backtank placeables (internal), and maps `crushed_osmium` to `crushed_raw_osmium`: 246 features became 243, all declared.

## GUI textures 2026-12-02: station, assembly and value board

Type-checked and unit-tested only, **not built or played**. Create's GUI sheets (`schedule_2`, `assemble`, `widgets`, `icons`,
`value_settings`) are copied from the player's jar at staging by `tools/gui_assets.py` (called from `build_content.stage`), never
committed; layout, uv and sizes are pure rules in `rules/gui_textures.rs` (`Gui`, `Blit`, `icon_button`, `brass_frame`, `bar_tiles`,
`cursor`, `train_piece`, `station_textbox`; 8 tests), drawn by `machines/gui_draw.rs` (`blit`: false when a sprite is not in the GUI
atlas, so a jar-less dev build keeps the flat drawing). `tools/test_gui_assets.py` checks the list against the rules.

| Screen | Drew | Draws now |
|---|---|---|
| Train Station window | flat panel, word buttons, "(edit)" text | `STATION` window, icon buttons on `BUTTON*` (new train / disassemble / schedule / confirm), pencils, text box in three pieces and speech tip, train icons from `assemble.png` with the fade, door label (short name, white with shadow) |
| Assembly window | flat panel, word buttons | `STATION_ASSEMBLING`, quit (`I_DISABLE`), assemble (wide `I_ASSEMBLE_TRAIN`), close (`I_PRIORITY_VERY_LOW`) |
| Value settings board | flat rectangles | outer background, two brass frames, bar background, label background, tiled bars, milestones, cursor in three pieces (icon-mode cursor is the frame only) |
| Ponder | textured (`gui/ponder`) | unchanged |
| Everything else (at the time: schedule editor, clipboard, toolbox, linked controller, stock ticker, filters, schematic table and cannon, display link, sequenced gearshift, frogport, requester, ...) | no screen: commands, chest views (`open_menu_with_input`), value boxes or the action bar | unchanged: there is no mod screen to texture |

What to look at in game: the sprite names (`create:gui/schedule_2` etc.) must be found in the GUI atlas as Ponder's `create:gui/ponder/widgets`
is (if a window is still flat with the jar present, that is it); the window and button positions against Create's (buttons at 73/84/94, 65);
the train icon fading in and out at the window's edges (`Host::sprite_tinted`, added to `compat/old_api.rs` by hand: `gen_compat.py` would
drop it); the board's frames and bar ends. Not drawn: the pressed button look (`BUTTON_DOWN`), the board's fade-in, option icons
(`AllIcons` for `ScrollOptionSettingsFormatter`), the 3D station and flag. The old value box screens' `Catnip` helpers
(`drawStretched`, `drawCropped`) have no source here: stretched scales the piece into the box, cropped takes its corner at its own size.

## Leftovers 2026-12-02: egg-fed burners, sand paper on copper, hand-opened Frogport, bells, scroll tick, girder curves, burner heads

Type-checked and unit-tested only (`tools/check_module.sh all`), **not built or played**. What to check in game:
- **Blaze Burner** (`machines/burner.rs`, `rules/burner_head.rs`):
  - An egg thrown at a burner with a blaze is eaten (`BlazeBurnerHandler.thrownEggsGetEatenByBurner`: 80 ticks of normal fuel, not on
    special fuel or a creative burner, `blaze_munch`). The game's `projectile_impact` hook is asked only while a burner is loaded
    (`hears_projectile_impacts` follows a counter its tick bumps). The splash-of-water extinguishing of a lit burner is NOT ported: the hook says
    nothing of what a thrown potion holds. A Deployer holding fuel in front of a burner now feeds it (`deployer_use.rs`: no overflow, the fuel's container
    comes back to the hand).
  - Goggles: right-click a burner that has a blaze with Engineer's Goggles (item stays) to put them on, empty hand to take them off
    (`Goggles` in the block entity, always in its update tag); drawn on the head, and on a burner in a carriage or other structure (from the block's data).
  - The head turns to the player while it heats nothing (`tickAnimation`: `LerpedFloat` chase 0.25 capped at 5 degrees a tick, facing when a basin is
    above), to the camera in a structure that only slides (piston, pulley, gantry, elevator) or a carriage, and along the carriage's motion for a
    conducting burner (quick turn, `+180` when the initial orientation is along X). A structure that turns in a bearing keeps the burner's `facing`
    (the draw has no hook to the structure's turn there). Check: walk round a burner on a carriage; a train with a schedule and a conductor burner turning
    to the way it goes and to you when it stops. The `Aim` of a carriage reverses the carriage's own pose ops (`rules::burner_head::to_local`).
- **Sand Paper on copper** (`machines/sand_paper.rs`, `rules::copper_weathering::scrape_result`): right-click a weathered copper block (Create's
  shingles and tiles, and vanilla's copper family by name) scrapes one stage, a waxed one loses its wax; `sanding_long`, the paper wears by one
  (not in creative; written a tick later, either hand). Check stairs and slabs keep their state and a door.
- **Frogport by hand:** replaced by Create's own screen on 2027-01-01.
- **Bells** (`machines/bell.rs`, the game's `bell_ring` hook): a Create bell's vanilla ring is cancelled and redone from `level_tick_post`:
  swing (block event 1), `peculiar_bell_use` (2, 0.94) or `haunted_bell_use` (4, 1). The Haunted Bell refuses a ring for 65 ticks, sends a dust pulse at dark
  spots within 10 blocks and for 20 ticks throws `soul` particles with a quiet `soul_escape`. Check that hitting, redstone and an arrow all ring
  with the new sounds and no vanilla bell sound.
- **`scroll_value` tick** (`rules/ui_sounds.rs`, `soundscape::ui_sound`): the value board's hover makes it (pitch 1.15 to 1.5 by the value, 0.25, once a tick);
  the elevator controls and the Display Board already did. Screen hooks can't play a sound, so they queue it and the next client tick plays it as a UI sound.
  Other screens with a scroll input (schedule, station) call `ui_sound(rules::ui_sounds::scroll_input(state, min, max))` on a wheel turn that changes the state.
- **Curves with girders** (`machines/track_item.rs`, `rules/trains/track_paver.rs`): a Metal Girder in the off hand sets the curve's `Girder` flag, takes
  `((segments + 1) / 2) * 2` girders (inventory first, the off hand's share a tick later; `track.not_enough_pavement`; none in creative) and puts a girder
  block each side of every straight run. Create's other pavement blocks (stone, slabs, walls) are not ported.

## Logistics screens 2026-12-02: clipboard, schematic table and cannon

Type-checked and unit-tested only, **not built or played**. New shared piece: `machines/screen_kit.rs` (one `ModScreen` at a time in a
static; the kit's hooks feed it frames, clicks, wheel, chars, keys and the server's messages, and send what it queues with
`kit::send(channel, text)` at the next client tick; `Ctx` draws: `fill`, `text`, `item`, `blit`, `icon_button`, `tooltip`). A machine opens
a screen from its `net_from_server` with `kit::open(host, Box::new(..))`. Pieces of Create's sheets for these screens are in
`rules/gui_textures_logistics.rs` (sheets `clipboard`, `schematics`, `schematics_2`, `toolbox`, `stock_keeper`, `stock_keeper_categories`,
`requester` were added to `tools/gui_assets.py` and the rules' `SHEETS`; the test reads every `gui_textures*.rs`).

| Create | Port | State |
|---|---|---|
| `ClipboardScreen`, `ClipboardEditPacket` | `machines/clipboard_screen.rs`, `rules/clipboard_screen.rs` (editor, wrap, hit test, wire; 18 tests) | done: pages, add / edit / tick / delete entries, page turn (arrows, wheel, Page keys), erase checked, save on close (placed: as it changes). `/clipboard` still works. |
| `SchematicTableScreen` | `machines/schematic_screen.rs`, `rules/schematic_screen.rs` | done, see "The schematic blocks' menus (2027-01-01)" |
| `SchematicannonScreen` | same | done, see "The schematic blocks' menus (2027-01-01)" |
| `StockKeeperRequestScreen`, category screen | `machines/stock_screen.rs`, `stock_screen_client.rs`, `rules/stock_screen.rs`, `stock_categories.rs`, `stock_grid.rs` | done, see "Stock Ticker screens 2026-12-02" |
| `RedstoneRequesterScreen` | `machines/requester_screen.rs`, `rules/requester_screen.rs` | done, see "Redstone Requester screen 2026-12-02" |
| `RadialToolboxMenu`, `ToolboxHandlerClient`, `ToolboxEquipPacket`, `ToolboxDisposeAllPacket` | `machines/toolbox_radial.rs`, `rules/toolbox_radial.rs` | done, see "Toolbox radial menu 2026-12-02" |
| `ToolboxScreen` | `machines/toolbox_screen.rs`, `rules/toolbox_screen.rs` | done, see "Toolbox screen and diving gear 2026-12-26" |

What to check in game: the sheet names (`create:gui/clipboard`, `schematics`, `schematics_2`) are found in the GUI atlas (a flat window with
the jar present means they are not); the clipboard's text lines against the paper's lines (Create's 150 px width, 9 px lines), the cursor, Enter
adding an entry, Backspace on an empty entry removing it, the checkbox sounds (`create:clipboard_check` / `clipboard_erase` as UI sounds), edits of a
held clipboard reaching the stack (next inventory tick), a placed clipboard updating as you type; the table's window offset `(-11, 8)` and the cannon's
`(-11, 0)`; that a sneaking empty-hand click reaches `right_click_block` (the hopper menu must not open).

Known differences: a mod screen cannot hold item slots (they belong to a container menu), so the table's and the cannon's slots stay on their hopper
menus and the screens carry the controls; the clipboard has no selection, copy, paste or Shift+Enter line break; page buttons are flat arrows; the
cannon's indicator lamps are not drawn and the placement settings are always shown; the table's folder button is inert.

Not done, and why:
- **Stock Ticker request and category screens, Redstone Requester screen:** done since, see their own sections below.
- **Toolbox screen:** done since, on a menu type of its own: see "Toolbox screen and diving gear 2026-12-26". The radial menu: see
  "Toolbox radial menu 2026-12-02".

## Item screens 2026-12-02: filters, Linked Controller, Sequenced Gearshift

Type-checked and unit-tested only, **not built or played**. Real mod screens (`mod_screen_open`), drawn with Create's textures
(`filters`, `filters_2`, `player_inventory`, `curiosities_2`, `sequencer`; staged from the jar by `tools/gui_assets.py`, layouts in
`rules/gui_textures_screens.rs`, flat fallback without them).

| Create class | Port |
|---|---|
| `FilterScreen`, `AttributeFilterScreen`, `PackageFilterScreen`, `LinkedControllerScreen` (+ menus, `FilterScreenPacket`) | rules `item_screen.rs` (layout, ghost rules, `View`/`Edit` codecs), client `machines/item_screen_client.rs`, server `machines/item_screen.rs` (sessions; opened from `filter.rs` for the two list filters, from `item_screen.rs` for the Package Filter and the Linked Controller) |
| `SequencedGearshiftScreen`, `ConfigureSequencedGearshiftPacket` | rules `sequencer_screen.rs`, `machines/sequencer_screen.rs` (client and server), `sequenced_gearshift.rs` (`program_at`, `configure`) |

Opening: List, Attribute and Package Filter on a click without sneaking (a reference item in the off hand still edits by clicks, as
before, until 2027-01-01); Linked Controller on a sneaking click; Sequenced Gearshift on a click. `/address` and the other commands are untouched.

Differences: a mod screen can't hold the real inventory, so the lower pane is a picture of the 36 slots (server snapshot) and a
click picks a COPY up on the cursor; ghost slots take a copy of one (components read from the real stack by the server), an empty
cursor clears, Shift-click is `quickMoveStack`. Nothing is ever taken from the inventory. The held item is drawn flat beside the
window. Attribute selector and sequencer inputs take the wheel only (clamped as `ScrollInput`); the tooltips list the options.
The edited item is written to the hotbar slot the screen opened from on the server tick after each message.

Check in game: sprite names `create:gui/filters` etc. found in the atlas (flat window otherwise); the window positions against Create's
(slots at 23/25, name tag slot count, buttons at 18/36/60/78 y 75); ghost click sets a copy and keeps its components (enchanted book);
Shift-click fills the next free slot and stops at a repeat; the Attribute Filter lists attributes of the reference item, add and
add-opposite work and a repeat is refused; the Package Filter text box edits the address (`/address` still works); Linked Controller
slots (12, gap after the 4th key) bind and the item still works; Sequencer rows: wheel over type, value and speed, End cuts the rows
below, closing sends the program and stops a running sequence; the screens close when the item leaves the hand.

## Schedule editor and Display Link screens 2026-12-02

Type-checked and unit-tested only, **not built or played**. Real mod screens replace the command stand-ins (the commands stay): the Schedule editor
(`machines/schedule_screen.rs`, `rules/trains/schedule_screen.rs`: `create:schedule_open` and `create:schedule_edit`, the edit goes to the held Schedule
through `schedule::store_edit` and the inventory tick) and the Display Link screen (`machines/display_link_screen.rs`, `rules/display_link_screen.rs`:
`create:display_link_open` and `create:display_link_edit`, applied by `display_link::screen_apply`). New sheets: `schedule`, `display_link`, `player_inventory`
(`tools/gui_assets.py`, `rules::gui_textures`). What to look at in game, and what is not drawn: `docs/trains.md` "Schedule editor and Display Link screens".

## Redstone Requester screen 2026-12-02

Type-checked and unit-tested only, **not built or played**. A real mod screen (kit: `machines/screen_kit.rs`) replaces the command stand-in; the
`/requester` commands stay.

| Create | Port |
|---|---|
| `RedstoneRequesterScreen`, `RedstoneRequesterMenu` (+ `GhostItemMenu`), `RedstoneRequesterConfigurationPacket` (+ `BlockEntityConfigurationPacket`) | rules `rules/requester_screen.rs` (layout, clicks, wheel, wire codecs, `apply_edit`, `can_interact`; 13 tests), glue `machines/requester_screen.rs` (server sessions and the kit screen), `machines/redstone_requester.rs` (`state_at`, `change_state`, opens the screen from the empty-hand click) |
| `AllIcons.I_PARTIAL_REQUESTS`, `I_FULL_REQUESTS` | `rules::gui_textures_logistics` (cells (2,12), (3,12) of `icons`); the window is the existing `REDSTONE_REQUESTER` piece of `requester` |

Wire: `create:requester_open` (server: pos, address, switch, 9 ghost items, 9 amounts, inventory picture), `create:requester_inventory` (server, every
10 ticks when the inventory changed), `create:requester_edit` (client, once, on close: address, switch, per slot "keep stack n" / "copy of inventory slot n" /
empty, 9 amounts). Applied in the player's own tick if the player has a session, is not in adventure or spectator mode and the block's box is within
4.5 + 20 blocks of the eyes (`canInteractWithBlock(pos, 20)`), through `RedstoneRequesterMenu.saveData` + `applySettings` (`apply_edit`).

Opening: empty-hand, non-sneaking right click (as `RedstoneRequesterBlockEntity.use`). It still registers the block for `/requester` and, if the screen
could not be sent, prints the old chat summary.

Differences: the lower pane is a picture of the inventory, a click picks a COPY up (as the item screens), the ghost slot takes the stack's components on
the server; amounts follow their slots (Create sends them by slot but applies them by list position, which shifts them when a slot is left empty between
two filled ones); the inventory key does not close; only Shift multiplies the wheel (Create has no Ctrl);
tooltip headers are not coloured (the kit's tooltips are plain text); the block is drawn flat at `(x + 245 + 6, y + 80 + 3)` size 48 (Create's `scale(3)`
model; the 6 and 3 are a guess from the filters' `scale(4)` at `(+8, +4)`); no click sounds, no cursor blink. The Display Link screen's range check is a
plain 20 blocks from the centre; this one is Create's exact rule.

Check in game: sprite `create:gui/requester` and the icons (flat window if not); the 9 slots at `x + 27 + 20 i`, `y + 28`, the amount numbers in the slot's
bottom right (also for 1); the wheel over a slot (Shift +10, clamped 1 to 256), over an empty one nothing; picking an item from the lower pane and clicking
a slot sets it, clicking with an empty cursor clears it (amount back to 1); Shift-click fills the next empty slot; the address box (click selects all,
right click clears, Enter lets go, text in grey); the two switch buttons turn green; confirm and Escape both save; a requester programmed at a Stock
Ticker opens with its order and keeps its recipes if untouched; walking 25+ blocks away before closing drops the edit; the block drawn at the window's right.

## Toolbox radial menu 2026-12-02

Type-checked and unit-tested only, **not built or played**. The key held opens the menu; letting go picks.

| Create | Port |
|---|---|
| `ToolboxHandlerClient.onKeyInput`, `clientTick` (cooldown), `renderOverlay` | `machines/toolbox_radial.rs` (`client_tick_post`, `hud`), decisions in `rules/toolbox_radial.rs` (`Menu::choose`, `marker`) |
| `RadialToolboxMenu` | `rules::toolbox_radial::Radial` (state, hover, wheel, click, number keys, `finish` = `removed()`), drawn by the `Menus` mod screen on `screen_kit` |
| `ToolboxHandler.getNearest`, `withinRange`, `distance` | `rules::reachable`, `nearest`, `packet_in_reach`; the server scans the cube around the player for toolbox blocks |
| `ToolboxEquipPacket`, `ToolboxDisposeAllPacket`, `ToolboxHandler.unequip`, `ToolboxBlockEntity.connectPlayer` | server half of `toolbox_radial.rs` (`equip`, `dispose`, `unequip`), run on the level tick; links stay in `toolbox.rs`'s state (its tick keeps the slot at half a stack and ends the link) |
| `syncData` of `CreateToolboxData` | `create:toolbox_links` (selected slot, linked slots, in range), sent when it changes |

Flow: the key goes down (`keys::held`, edge, nothing open, `Host::playing`) -> `create:toolbox_request` -> the server answers `create:toolbox_menu`
(state, selected box, boxes, each compartment's item and whether it holds any) -> `kit::open`. The screen ends when the key is let go
(`tick`), Escape or a click; what was chosen goes as `create:toolbox_equip` / `create:toolbox_dispose` (`kit::send`) and the server does it on its
next level tick. `AllGuiTextures` pieces (`TOOLBELT_*`) and `AllIcons` (`I_TOOLBOX`, `I_FLIP`, `I_REFRESH`, `I_DISABLE`) are in `gui_textures_logistics.rs`
(sheets `widgets` and `icons`, already staged).

Since 2027-01-01 the key is a registered one (`keys.rs`), which an agent can press once it is bound to a letter; the 1 to 8 keys are the digits.

Differences from Create: the server builds the list (nearest first; Create's client sorts by a random id); the wheel works near the middle (Create's
`mouseScrolled` uses the pointer's Y for X, so it only worked on a near-square window); names are made from ids ("Iron Pickaxe"), so renamed or enchanted
stacks show the plain name; items are flat, not Create's 3D elements, and the icons' half-pixel nudges are left out; the ring fades on wall-clock time
(no partial ticks); Escape closes and still does what the hovered slot says (as Create's `removed()` does); no `cleanItemNBT`. The links are saved
with the player since 2026-12-26. The deposit and unequip now do move items (the `unequip` deposit into the compartment, `Dispose all` into the box), which the sneak
click's stand-in did not.

Check in game: hold Left Alt near one toolbox (the 8 compartments appear, empty ones as the plain slot, filled ones with the item; hover highlights and
shows the name; release over one to link the selected hotbar slot, the slot fills to half a stack and a marker shows under it); near two or more (pick a
box first, right click goes back); with a linked slot selected (centre button unequips and puts the stack back, right click on it goes to the box list
with more than one box); walk away more than 10 blocks and hold Alt on a linked slot (detach choice: "Stop tracking and keep item"); the deposit slot on
the right returns the whole inventory (the hotbar too) into the box(es) in reach; the digit keys 1 to 8 pick a compartment; a click closes it and Alt held
does not reopen it until released; the markers (`TOOLBELT_*`) sit over the right hotbar slots in and out of range; the sheets `create:gui/widgets` and
`icons` are in the atlas (flat grey squares otherwise).

## Stock Ticker screens 2026-12-02

Type-checked and unit-tested only, **not built or played**. The request screen and the category screen are real mod screens on the kit
(`machines/screen_kit.rs`), drawn with Create's `stock_keeper`, `stock_keeper_categories` and `player_inventory` sheets (pieces in
`rules/gui_textures_logistics.rs`; flat fallback without them). The `/stock` commands are untouched (`stock_ticker.rs` split `send` and `program` into
quiet `send_order` / `program_order` that the screen's server half shares). Channels: `create:stock_down` (server to screen), `create:stock_up`.

| Create | Port |
|---|---|
| `StockKeeperRequestScreen` (layout, grid, categories, search, order list, scroll bar, sounds) | rules `stock_screen.rs` (layout numbers, `Browser` state machine, wire codecs), `stock_grid.rs` (the shared grid: `Grid`, `Bar`, `Scroll`, the NUMBERS font; the Redstone Requester screen should reuse it), client `machines/stock_screen_client.rs` |
| `StockKeeperRequestMenu`, `LogisticalStockRequestPacket`, `LogisticalStockResponsePacket` | server `machines/stock_screen.rs`: session per player, stock sorted into the ticker's categories and sent in parts of 100 (`divide_for_sending`), refreshed every 15 ticks |
| `PackageOrderRequestPacket`, `StockKeeperLockPacket`, `StockKeeperCategoryHidingPacket` | `Up::Order` / `Up::Lock` / `Up::Leave` in `machines/stock_screen.rs` (order revalidated against an accurate stock, then `send_order` or `program_order`) |
| `StockKeeperCategoryScreen`, `StockKeeperCategoryMenu`, `StockKeeperCategoryEditPacket`, `StockKeeperCategoryRefundPacket` | rules `stock_categories.rs` (layout, `Editor`, codecs), `stock_screen_client.rs`, `stock_screen.rs` (`edit_categories`) |
| `StockTickerInteractionHandler`, `StockTickerBlock.useItemOn`, `BlazeBurnerBlock` | `stock_screen.rs` hooks: `interact_entity` on the seated keeper, Blaze Burner clicks; `stock_ticker.rs` block click opens the category screen when a keeper is present |

Opening: click the seated mob (or a Blaze Burner) beside the ticker for the shop (a Shopping List in the hand is handed over instead); click the ticker
for the category screen (needs a keeper, as in Create); `/stock screen` and `/stock categories` open either one without a keeper. The ticker keeps its
categories as `Categories` (filter stacks) and each player's folded ones as `HiddenCategories`.

What to check in game: the sprite names `create:gui/stock_keeper` and `stock_keeper_categories` found in the atlas (flat window otherwise); the window height
against the screen (`window_height`), the items' 9 columns at 20 px, the NUMBERS counts, the header rows and fold arrows, the scroll bar's size and drag
(the handle follows the pointer while the button is down; released by `screen_mouse_button_released_pre`), wheel over an item changes the order, Shift
adds a stack and Ctrl ten, right click removes, the order row (nine kinds, `[+n]`), `@mod` and `#tag` searches (the `#` one asks the server), the Send
button, the "Request Sent!" banner and its fade, the lock button (network owner only) and its tooltip, "Configure" with a Redstone Requester or Table
Cloth in the hand, the address remembered, the category editor (taking a filter from the inventory picture, rename, move, delete, refunds), and that
the window closes when the player walks away, the ticker is broken or the keeper leaves.

Known differences from Create:
- No JEI sync button, no craftable-recipes strip, no keeper or Blaze Burner drawn beside the window,
  no custom cursor while dragging the scroll bar, no click-to-place cursor in the text boxes, no item tooltips beyond the name.
- A mod screen holds no item slots: items on the wire are numbered per session (`kid`) and the server looks the stack up, so an order cannot name what the stock
  does not hold. The category editor takes a filter from a picture of the inventory, and only when the screen closes (replaced or deleted filters go back then).
- Items at the grid's edges are drawn only when they fit entirely inside the scissor (slots and counts are cut, the item is not); the hover enlarges by 7.5% as in Create.
- The Blaze Burner click goes through `right_click_block` / `use_item_on` after `burner.rs`, whose own item uses win; a keeper is not required for `/stock screen`.
- The "Send" label and the banner fade by switching rather than by alpha (text has no alpha in the kit).

## Play-test 2026-12-02: screens (build 4a510f0)

- **Redstone Requester screen: works in game.** Create's textures load (`requester`, `player_inventory`, `widgets`, `icons`), slots, the wheel amount, the
  address box and the partial/full switch all respond, and confirm saves.
- **Fixed after the test (`screen_kit.rs`, not yet built):** a closing screen's message went out one client tick late, so a block clicked again at once
  reached the server first; the late edit then landed on the new session and ended it, and the next edit was dropped. The kit now ticks the screen
  before sending, so the edit leaves in the same tick. Covers every kit screen.
- **Stock Link placed by a player: right (2026-12-25).** Looking 57 to 59 degrees down at a Packager's top gives `face=floor` and links
  the Packager; a shallow look gives a wall link, as in Create. The old report no longer reproduces.
- **Stock Ticker screens: played 2026-12-25 on `native-fe2aeab-7d372f0a4848`.** A villager on a Seat beside the ticker opens the shop. Seen right:
  the window and its sprites, counts, click / Shift (a stack) / Ctrl (ten) / wheel / right click, the nine-kind order row, the name on hover,
  `@create` and `#c:ingots` searches, the lock and its tooltip, the remembered address, Send with its banner, the package in the Packager with the
  right contents and address, the category editor (filter taken, name saved), sorted and folded categories, scrolling by wheel, and the window
  closing when the player goes away. Not played: dragging the scroll bar, moving and deleting categories, "Configure", a Blaze Burner keeper.


## Encased Fan particles

Since 2027-01-01 a fan's air is Create's own `air_flow` particle: the client works out the fan's current itself (`fan::client_air`, looked up
again every 30 ticks), adds the particles and moves each of them along it (`machines/fx.rs`, `Flows`), with `morphAirFlow`'s colours, Create's pictures and the
extra particles each type throws. The rules are `rules/fan_particles.rs`. The server only sends the sparks of the items being processed.
See "Create's own particles" above.

## Blaze Burner effects 2026-12-03

Type-checked and unit-tested only (`tools/check_module.sh all`), **not built or played**. Rules are `rules/burner_effects.rs` (pure, tested); the glue is
`machines/burner.rs` (its module doc lists the differences). What was ported:
- **Burner particles** (`BlazeBurnerBlockEntity.spawnParticles`): once a client tick, a large-smoke puff (always over an open top, one in eight under a
  basin) and, from fading up, a flame (soul flame when seething) round the head. From the burner's `block_entity_client_tick` (`parts.rs` -> `burner::observe`,
  `ClientHost::add_particle`). Needs `flame`, `soul_fire_flame` and `lava` particle keys (`compat::host_services` registers them).
- **Fuel burst** (`spawnParticleBurst`): twenty flames (soul flames for a Blaze Cake or a creative cake that makes it seethe) when a player's click is taken
  (`try_insert`), sent by the server with `send_particles` (count 0 = velocity).
- **Crackle** (`BlazeBurnerBlock.animateTick`) and the **Lit Blaze Burner's `animateTick`** (large smoke, crackle, soul or lava): Horizon has no block
  `animateTick`, so the client tick asks it with the chance vanilla's random sampling (667 tries of range 16 and 32, `nextInt(r) - nextInt(r)` per axis)
  would give that block from the camera (`animate_chance`, checked to sum to the tries over the whole box).
- **The head's rise** eased (`headAnimation` chase 0.25, started at 0 when first drawn) over a basin or a Fluid Tank; the Blaze model switches to its active look
  once `animation > .125`, as in Create. A Ponder scene's burner still goes up at once.
- **The scrolling flame** (`blaze_burner/flame`, drawn from `block_above`, rotated with the head, full bright) with `draw_terrain_model`'s UV shift over
  `blaze_burner_flame_scroll` or `..._superheated_scroll`; a hidden model (`blaze_burner/flame_sprites`, `tools/content/burner.py` `FILES`, committed JSON) names the
  two sprites so the game loads them, as the belt's does.

Differences and what to check in game:
- **The Lit Blaze Burner now has a block entity** (Create has none; `tools/block_entities.txt`), only so it ticks on the client. A lit burner already in a world
  has none until it is lit again, so it shows no smoke there. Its smoke is `add_particle`, not `addAlwaysVisibleParticle` (not seen from far away).
- **Unverified guess: the scroll sprites' size.** `FLAME_SCALE` (0.5, 0.5) assumes `blaze_burner_flame_scroll` and `_superheated_scroll` are twice the 16x16
  flame in each direction (Create scrolls half the sprite's width and height). If the flame shows the wrong part of the texture, change `FLAME_SCALE`. Also unchecked:
  that the flame model uses `create:block/blaze_burner_flame` (the source of the shift), and that `draw_terrain_model` shifts it like the belt's.
- The burst is made by the server for every player near and only for a player's click: a Mechanical Arm or Deployer feeding the burner makes none (Create's server
  side makes none either). The crackle is `play_local_sound` on the blocks' group; a hot burner is not heard far.
- Not ported: the stock keeper's look (`LOGISTICS_HAT`, flame beside a Stock Ticker), the capture particles, and the particles and crackle in a Ponder scene
  (a virtual burner makes none in Create either).
- Check: a fuelled burner smokes and throws flames, a soul-flame ring when seething; clicking fuel on it bursts; a basin above raises the head smoothly over ~1 s,
  and the flame texture scrolls under the basin (faster when hotter); lit burners smoke, crackle and spit lava (soul ones souls); crackle every few seconds
  near a burner.

## Toolbox screen and diving gear 2026-12-26

And what was found missing beside them: worn armour, the Cardboard Armour, striated ores, the advancements, a train's blow, and data.

- **Toolbox screen** (`machines/toolbox_screen.rs`, `rules/toolbox_screen.rs`): a menu type of the mod's own (`data/create/horizon/menu/toolbox.json`,
  `Registrar::menu_part`) with a slot for each compartment. The server works every click out on the box's 32 slots (`rules/menu_input.rs`) and sends
  everyone looking in what it shows. Played.
- **Diving gear** (`machines/diving.rs`): the air left above the hotbar, the boots' walk and jump under water, the netherite ones' walk through lava,
  no flames on the wearer's own screen. In third person they flicker: nothing in the render state turns off an entity's flames. Played.
- **Worn armour** (`tools/content/worn_gear.py`, `machines/worn_gear.rs`): equipment assets name Create's sheets, which `atlases/blocks.json` takes
  from the player's jar; the tank and its cogs are a render layer. Trims take vanilla's look.
- **Cardboard Armour** (`machines/cardboard_armor.rs`): only the client knows its own player's pose, so the server tells everyone who is a box.
  The belt, the hop, the view from inside and the crawl through a one block gap were played; two players weren't.
- **Striated ores** (`machines/layered_ore.rs`): the feature type `create:layered_ore`. `/place feature create:striated_ores_overworld` tests it at once.
- **Advancements** (`machines/advancements.rs`, `rules/advancements.rs`, `tools/content/advancements.py`): all 102 load. Who placed a machine is kept
  as `Owner` in its block entity. A machine calls `award(host, pos, ID)`, and the award is given at the end of the tick, because a block entity is out
  of the world during its own; `award_now` is for a block about to go. A new award needs a line in `OWNED` if a machine gives it. Only "train portal"
  can't be had: no train crosses dimensions. An item predicate on `minecraft:trim` is silently ignored, hence `player_item_smithed`.
- **Run over** (`rules/run_over.rs`): a carriage faster than 0.35 blocks a tick hurts and throws what it hits, as `handleDamageFromTrain`. The client
  finds its own player hit and says so (`create_rs:run_over`); the server believes it only near a carriage. Played: a cow, a zombie, a villager and an
  iron golem hit at 21 blocks a second, a survival player at 14 (killed, with the death message), "Road Kill" for the driver; a slow train only pushes.
- **Data:** everything in Create's jar under `data/` was compared with `content/` (recipes, tags, damage types, data maps). The missing recipes and tags are in
  `tools/content/tags_and_recipes.py`; `minecraft:bypasses_armor` there is the one that changes play (crushing, drills, saws, fans). Copying a
  Clipboard, filter or Schedule in the grid is a recipe kind of the mod's own (`machines/item_copying.rs`). Left out: entries for other mods, and
  `contraption_type` and `mounted_item_storage_type` tags, whose registries don't exist here. Played: copying a package filter, three of the recipes,
  the armour that crushing goes through, the diving boots on a belt.
- **`python tools/check_tags.py`** looks every tag entry in `content/` up in the game's jar and our own content. Run it after touching tags: a block tag
  that names a missing `#tag` stops ALL of the mod's content from loading.
- **Crafting Blueprint** (`machines/blueprint.rs`, `blueprint_screen.rs` and their rules): plates of 1x1, 2x2 and 3x3 made of a thin block for each cell,
  Create's models and Create's screen.
- **Item strip** (`machines/item_strip.rs`, `rules/item_strip.rs`): what the Blueprint's cell or the shop under the crosshair needs and gives, over the
  hotbar. The client sends the block it looks at; the server, which has the recipes and the stock, sends what to show. Another block gets one by adding a
  function that returns a `Strip` and naming the block in `has_strip`. A shopkeeper looked at with a Shopping List in hand is sent as a place
  no block can be at (`rules::keeper`).
- **Chain Conveyors by hand** (`machines/chain_interaction.rs`, `rules/chain_interaction.rs`): a chain is no block, so the client finds the chain or
  wheel the look meets (from the conveyors whose client tick it heard) and takes the use key before the game does. Wrench: hang from it
  and ride, or sneaking take the chain off; a package in hand is hung on it; a Frogport's place is chosen; any other hand takes a package off.
  The server does the clicks with its next level tick. A hanging player's movement reports get their ground flag (as on a structure), or a
  server without flight would kick it. `chain_conveyor.rs` keeps the joining, with Create's preview of the chain and what it costs.
  Played on `native-fe2aeab-e54a1502b068`: joining (short of chains and with enough), a ride round two level wheels, on at the third by looking
  at it, down a steep chain to the floor (no fall damage), the pose from behind and in front, letting go, taking a chain off in survival, packages on and off a
  chain and a wheel, a Frogport's place chosen near and too far, the shopkeeper's total; on `native-fe2aeab-8b9d3e75aace` the running chains and the wheel's outline. Two players weren't tried.

## Connected textures 2026-12-25: every other block

Casings and what is encased in them, glass, windows and panes, layered stone and pillars, copper roofs, scaffolding, girders, chassis,
gearboxes, Mechanical Crafters, Brass Tunnels and Fluid Tanks join. All were seen in game (`native-fe2aeab-9ab5f2f06885`), not compared
side by side with Create in Java.

- **Rules:** `rules/ct_blocks.rs`: the blocks, the sheet of each face, and what counts as joined. A new block with a connected
  texture needs a line in its table.
- **Glue:** `connected_textures.rs`, one `FaceSpritePicker` (`Hooks::register_face_sprite_pickers`). It only sees faces in the chunk mesh, so
  a block with `render_shape: ENTITYBLOCK_ANIMATED` can't use it; the gearbox's casing moved to the chunk mesh for that.
- **A picker can't read block entities**, and a change of their data doesn't rebuild the mesh. Tanks and crafters have `joined_*` states and
  the Brass Tunnel a `joined` one, which their ticks keep right; blocks from older saves get them within two seconds.
- **On moving structures** the mesher isn't asked: `rules/ct_faces.rs` ("What holds a structure together" above).
- **Pillars and metal scaffolding** (`machines/palettes.rs`, `rules/connected_pillar.rs`, `rules/metal_scaffolding.rs`) keep Create's states
  through `state_for_placement`, `update_shape`, `on_place` and `tick_block`. Scaffolding can be stood on, climbed and sneaked through
  (`scaffolding_collision` in its declaration), and stacks when clicked with its own item. Played in survival
  (`native-fe2aeab-3b0c6c631732`). Pillars from older saves join once a pillar in their column changes.
- **Not done:** the vault still draws itself (below).

## Connected textures 2026-12-03: Item Vault

Seen in game on 2026-12-22 (`native-11cd443-0ac8b34aed1b`, daylight): a single vault, 1x1x3, 2x2x4 and 3x3x5 along z and 3x3x5 along x join and are lit.
Breaking the front centre block of a 3x3x5 splits it into smaller vaults that draw as such; two side by side keep their borders; at night
they are dim, not black. Not tried: the Wrench, and a comparison with Create in Java. A play-test found that a merged 3x3 Item Vault looked like nine separate
blocks: the port drew no connected textures anywhere. The vault now draws Create's (`ItemVaultCTBehaviour`).

- **Rules:** `rules/connected_textures.rs` ports `ConnectedTextureBehaviour.buildContext` (up/right directions, UV reversal), every
  `AllCTTypes` type (sheet size, requirement, `getTextureIndex`), `CTSpriteShiftEntry.getTargetU/V`, and what `CTModel` does to a quad
  (vanilla's `FaceInfo` corners, `BlockFaceUV` rotation, a blockstate's `x`/`y` turn). `vault_faces` gives a vault block's outer
  faces, each as a quad on the right sheet (`VAULT_TOP/FRONT/SIDE/BOTTOM`: `_medium` for a vault that isn't `large`, `_large` for one
  that is) plus the plain `_small` quad as a fallback. `rules/item_vault.rs` gained `contains` (same vault = same controller). 11 tests, plus one for `contains`.
- **Glue:** `machines/item_vault.rs` sends `Controller`, `Size` and `Length` in an update tag, syncs a block whenever they change, and
  draws in `block_entity_submit` with `draw_quad` (6 quads at most, inner faces left out), then `keep()`.
- **Sheets:** Create's art, read from the player's own jar by the `[[jar]]` layer; the package carries none of it. The blocks atlas
  lists every `textures/block/**` file, so a sheet in the jar should be a sprite `draw_quad` finds (`create:block/vault/vault_top_medium`).
- **Ponder:** a scene draws a block's own model as well as its block entity, so there the vault shows its plain model only.

**Why the block entity draws it, not the chunk mesh.** Horizon has no hook into section meshing (`docs/design/mod-api/section-meshing.md`
is a proposal), and its OptiFine CTM support joins by block, not by Create's "same vault" rule. An overlay on the chunk-mesh model
would z-fight and be lit by the block's own cell, which is dark inside an opaque block. So the vault leaves the chunk mesh
(`render_shape: ENTITYBLOCK_ANIMATED`, `tools/content/item_vault.py`) and its block entity draws each face. Everything a face needs is
the block's own `Controller`/`Size`/`Length` and state (a vault's blocks all hold the same), not its neighbours, so the geometry is kept
and rebuilt only when those change. The block also says `occludes: false`. Without it, its cell would get no light (a block entity's draw is lit by its own cell)
and the quads would be black.

Costs of that choice (also at the top of `machines/item_vault.rs`):
- Light passes a vault block as it passes leaves (one level less), so a vault wall doesn't fully darken the room behind it.
- The faces are lit flat by the block's own cell: no smooth lighting or ambient occlusion, a little darker than the stone beside them.
- Blocks beside a vault draw their faces against it, hidden but drawn.

**What to check in game** (build, then `create-new`):
1. One vault block: it looks like Create's single vault (the `_medium` sheet's lone tile), all six faces, the right way round.
2. A 1x1x3 line along x and another along z: the sides run as one long vault with no seams; the two ends show the front; top and bottom
   join along the length.
3. A 2x2 and a 3x3 vault (`large`): the 3x3 uses the `_large` sheets; the front shows one picture across nine blocks, and the sides,
   top and bottom run together. Compare with Create in Java if you can: a face that is mirrored or turned 90 degrees means a frame or
   UV-rotation mistake (`vault_frame`, `VAULT_MODEL`), so note which face and axis.
4. Two separate vaults side by side, which Create keeps apart (different axes, or past the maximum length): a seam between them.
5. Break a block of a 3x3: the vault splits and every block shows its lone texture again within a second. Wrench a top face: the block
   turns and stands alone.
6. Lighting: a vault in daylight and in a dark room with a torch. Faces should be lit, not black. Check whether the flat lighting
   bothers you.
7. `latest.log`: no panics; frame time with a few large vaults on screen.

If a vault is invisible, no sprite was found at all: check that Create's jar is layered (`[[jar]]`).
If it shows the plain small texture on every block, the `_small` fallback is being drawn, so the sheets didn't load.

**Next steps (not done):**
- **Casings** (`andesite/brass/copper/shadow_steel/refined_radiance/railway_casing`, OMNIDIRECTIONAL via `EncasedCTBehaviour`): they are
  plain blocks with no block entity, and they connect by their neighbours' blocks (`CasingConnectivity`: same casing, side valid, not
  blocked), not by saved data. Doing them the vault's way needs a block entity per casing, plus a server tick that saves which
  neighbours connect (a mask, as `Rims` does for pipes) so the drawing can be kept. Encased shafts and cogs already have block
  entities (`machines/encased.rs`) and join the same casing walls. The rule side is ready: `CtType::Omnidirectional`, `default_frame`,
  `build_context`.
- **Linear chassis** (`LinearChassisBlock.ChassisCTBehaviour`: OMNIDIRECTIONAL `linear_chassis_side`/`_end`/`_end_sticky`, its own up,
  right and horizontal reversal): it has a block entity; it needs its frame ported and the connected-neighbour mask.
- **Mechanical Crafter** (`CrafterCTBehaviour`: front `BRASS_CASING`, sides VERTICAL/HORIZONTAL `crafter_side`, `reverseUVs` by
  facing; connects to crafters with the same facing that `CrafterHelper.areCraftersConnected`). It is drawn by `machines/crafter.rs`
  already, and the crafter world knows its connected groups.
