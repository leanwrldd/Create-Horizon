# Contraptions

The engine that lifts a group of blocks out of the world, moves or turns it and sets it down
(`native/api/src/machines/contraption.rs` has the design; the rules are
`native/kinetics/src/rules/contraption.rs`), with the first blocks that use it:

| Block | Behaviour |
|---|---|
| Mechanical Piston, Sticky Mechanical Piston | With Piston Extension Poles behind it, takes the poles, a head and the line of blocks in front (and what slime, honey and attached blocks hold on to) and moves them along its facing by RPM / 512 blocks a tick, up to the length of its poles, until something is in the way or the rotation stops; the sticky one pulls the block in front back. A negative speed extends a piston facing east, as in Create; an empty hand assembles it, a slime ball makes a piston sticky |
| Piston Extension Pole, Mechanical Piston Head | The poles set the range; the head only exists on an extended piston |
| Mechanical Bearing | Takes the block in front of it and what holds to it, turns it about its axis at the speed of the shaft out of its back, and sets it down at the nearest right angle when the rotation stops, an empty hand clicks it, a wrench turns it or it is broken |
| Linear Chassis, Secondary Linear Chassis, Radial Chassis | Hold on to the blocks in a line (up to their range, on each sticky end) or in a ball (the radius around a radial one, through its sticky sides) when a structure gathers them. A slime ball or Super Glue on a side makes it sticky, a sneaking empty hand takes the glue off, the range is set on the value box that shows with a Wrench in hand, holding Ctrl for every joined chassis ([Settings](Settings.md)), and the Wrench turns a chassis; the sticky sides turn with a rotating structure. Played |
| Super Glue | Right-click a block, then another: the box between them is glued when the blocks in it hold together (one use of the glue's 99, free in Creative); sneak-click forgets the first corner; a left click takes off the glue you look at. In the off hand it glues every block you place to the one you put it on. Blocks in a glued box move together when a structure gathers one of them, and the structure takes the glue along and puts it back where it lands. The glue is saved in a level attachment (see the module's header) and outlined, with Create's texture, for whoever holds the glue. Played |
| Windmill Bearing, Windmill Sail Frame, Windmill Sails (white and 15 dyes) | The Windmill Bearing is the Mechanical Bearing that makes the rotation: 1 RPM for each 8 sail blocks (wool and sails) in its structure, up to 16, 512 su per RPM, clockwise or the other way (the Wrench on a side of the bearing toggles it); it assembles by hand with nothing turning it and refuses fewer than 8 sails. A sail breaks a fall and gives a small bounce (its bare frame does neither). A sail faces the way you look; a dye recolours it (again: the sail beside the click, then the whole plane), shears take the canvas off, a sail or frame used on a sail lays the next of a row. Played with 49 white sails (dye, shears and colours not) |
| Gantry Shaft, Gantry Carriage | A carriage on a turning, unpowered gantry shaft takes what it holds and runs along the rail at RPM / 512 blocks a tick (0.49 at most) until the shaft's end, something in the way, the shaft gone or powered; redstone powers the whole line of shafts, and a powered shaft turns with the carriage instead. The shafts join into start, middle, end and single parts. An empty hand on the carriage asks it to start. Played, with a drill on it: both ways, stopped and sent on by redstone, sent on when the line is made longer |
| Rope Pulley, Rope, Pulley Magnet | Takes what hangs from the magnet (or lowers the rope alone and picks up what it meets) and pays the rope out or in at RPM / 512 blocks a tick, drawn as it goes; sets the structure down and the rope back as blocks where it stops, reaches its length (384, or the world's floor) or meets something. Breaking a rope takes the rest of it. Played |
| Portable Storage Interface, Portable Fluid Interface | A stationary interface links with one on a structure that stops facing it (in its cell or the next, not powered) and stands for all the structure's chests, barrels, shulker boxes, Item Vaults, Toolboxes, Depots and Creative Crates (items) or Fluid Tanks (fluids) while linked: funnels, chutes and hoppers insert into and take from it, a comparator reads 15, pumps and pipes fill and drain it. The structure is held still beside it (a stall the piston and the bearing, so the windmill, follow) and goes on once nothing has moved for 60 ticks (`psiTimeout`). A train isn't held: an interface on one links while it stands or passes at 5 blocks a second at most. Redstone keeps one from linking and lets go of one that has. The middle and the top come out as the link forms. Played on a piston and on a train |
| Elevator Pulley, Elevator Contact | An empty hand on a turning pulley takes the cabin under it (exactly one horizontal contact in it) and makes the contacts in a line in front of that contact its floors; redstone on a floor's contact calls the cabin, which speeds up and brakes onto the floor, and the contact there powers while it stands. An empty hand again sets the cabin down. A click on a contact with anything but the Wrench opens its screen: the floor's short name (up to 4 letters), its description and which doors open there; a floor with no name is numbered. In the cabin, the Contraption Controls show the chosen floor (white where the cabin is or goes, orange otherwise), the wheel over them picks another and a click calls it. Played |

A structure is saved in the controller's block entity in Create's layout (`Anchor`, `Blocks.Palette`,
`Blocks.BlockList`), is out of the world while it moves, and is drawn by the controller's block entity;
a reload resumes it. Players, mobs and items stand on a moving structure and are carried or pushed by it, and go with its
blocks when it is set down. Blocks in it draw their block entity too and join their
textures. A controller destroyed by an explosion loses its structure. A structure can be held still (the `Stalled` flag of the controller, which every controller honours; the Portable Interfaces and the actors use it). Tested in
game (build `8d883ba`): extend and retract, sticky pistons and the slime ball, stopping at an obstacle, slime
structures, the bearing turning and setting down every way, save and reload mid-stroke, and breaking a
controller while it runs. The gantry, Rope Pulley and Elevator Pulley
were played on 2026-12-26: each module's header lists its own
differences. The ones worth knowing:

- **Bearings that hang**: a Mechanical, Windmill or Clockwork Bearing on a turning structure, facing along the axis it
  turns about, keeps what it holds upright: the cabins of a Ferris wheel (Create's `StabilizedContraption`). Every block of
  the cabin works as on any structure (seats, chests, actors), and it is set down hanging from its bearing. On a cart only a bearing facing up
  or down does so. Here such a load shares its structure's storage; in Create it has its own.
- **Super Glue**: a glue is a box in a level attachment, not an entity, so nothing else can push or kill it; the
  corners come from the block clicked; two clicks wear only the glue in the main hand.
- **Windmill**: the structure turns at the network's speed, which is its own output unless a faster source drives
  the network. A Copycat Panel counts as a sail when its material does.
- **Gantry**: the structure is kept by the gantry shaft the carriage started on (Create keeps an entity), so
  that shaft can't be moved and a shaft runs one carriage at a time; the carriage's wheels aren't drawn;
  powering and a carriage losing its shaft are polled.
- **Rope Pulley**: no mirrored pulleys (several on one structure), the world's floor is
  taken as -64 in the Overworld and 0 elsewhere.
- **Portable Interfaces**: the structure's storage is chests, trapped chests, barrels, shulker boxes, Item Vaults, Toolboxes, Depots, Creative Crates, Fluid Tanks and Creative Fluid Tanks (not another mod's container; a double chest is two storages); it is read and changed in the controller's saved structure, in position order; every controller (piston, bearing, gantry, rope pulley, elevator) holds a structure still for an interface (unplayed on the gantry, rope pulley and elevator); the top's yaw about its axis may differ from Create's.
- **Elevator**: the cabin's contact is a Redstone Contact, as Create's (the Wrench makes one that faces the floors
  an Elevator Contact; the placed item doesn't); a name taken away is numbered again at once (Create leaves it empty until the
  world is loaded again).

The Contraption Controls block itself is on [Kinetics](Kinetics.md#machines), with the modules it was ported with; what it does on a moving structure is under Actors below.

## Actors on moving structures

Blocks that act while the structure they are part of moves (`MovementBehaviour`; the engine hook is
`native/api/src/machines/actor.rs`, the behaviours `actor_tools.rs`, the rules `rules/actor.rs`,
`harvester.rs`, `plough.rs`):

| Block | Behaviour |
|---|---|
| Mechanical Drill, Mechanical Saw | On a moving structure break the block in front a stage at a time (`BlockBreakingMovementBehaviour`: the structure waits for the block, the crack shows, the speed is the structure's motion over 500) and hurt and throw what they run into. The Saw fells the tree it cuts. Drops go into the structure's chests, barrels, shulker boxes and vaults first; the rest is thrown out. The Drill's head and the Saw's blade turn with the structure's speed |
| Mechanical Harvester | Placed against a wall, on a moving structure it reaps grown crops, sugar cane, leaves (with shears), berries, cocoa and the like in the cell in front and replants (`HarvesterMovementBehaviour`: seeds stay in the ground, `harvestPartiallyGrown` off, `harvesterReplants` on) |
| Mechanical Plough | On a moving structure breaks plants without a collision box (and snow), never over farmland, and tills the dirt, grass and paths under it with a hoe (`HoeItem`: coarse dirt and rooted dirt become dirt); throws entities without hurting them |
| Deployer | On a moving structure it takes its item from the structure's storage and uses or punches the cell two blocks in front at each new position, as the stationary one does (a block being mined holds the structure still, a punch every 20 ticks); the hand is saved with the structure each time it changes. Its hand is drawn reaching out over each block it passes, and knocking while it mines |
| Andesite Funnel, Brass Funnel | On a moving structure take the items lying in the cell they enter into the structure's storage (the filter decides) or, extracting, drop one (or the filter's count) from it into the cell |
| Dispenser, Dropper | On a moving structure they work at each new block position (`DispenserMovementBehaviour`), topping up from the structure's storage. A Dispenser shoots arrows, eggs, snowballs, bottles, potions, wind charges, rockets and fire charges with the structure's speed added (rockets without it), primes TNT, spawns from eggs, fills and empties buckets and bottles, lights, fertilises, shears, brushes, waxes, puts armour, heads, saddles, chests and carpets on, charges respawn anchors, turns dirt to mud, lets fish and the like out of their buckets, finishes golems and withers, and sets down shulker boxes, boats, minecarts and armour stands. Anything else, and everything from a Dropper, is thrown out. A container in front gets the item instead; a full one leaves it where it is |
| Contraption Controls | The Controls' `Disabled` and `Filter` decide which actors start disabled on the structure: no filter stops all of them, a filter item stops the actors of that block. A click on the way switches them; what is off stands still to look at, and the Controls are set down as they were switched. On a train, Controls set to a door switch it on every carriage |

The piston, the bearing (so the windmill), the Gantry Carriage, the Rope Pulley and the Elevator Pulley all
run actors and are held still by them; the rest of the actors, the structure's storage and the stalls follow
Create's `tickActors`: an actor's position is the block's centre plus its active-area offset turned with the
structure; a new block position (or the first movement) calls `visitNewPosition`. Per controller:

- **Rope Pulley:** the structure slides up and down the rope (`toPosition`: the anchor, `initialOffset - offset`
  up); a stalled rope pays out no more (`moveAndCollideContraption` returns early) and a rope that turns round
  or stops stops its actors (`LinearActuatorBlockEntity.onSpeedChanged` calls `Contraption.stop`: cracks
  cleared, positions forgotten, the contexts kept). The Roller sleeps on it (`PulleyContraption`).
- **Gantry Carriage:** the structure slides along the shaft's facing; a stalled gantry doesn't move
  (`!isStalled()`) but the shaft under it is still checked at the shaft's own speed (`checkPinionShaft`), a
  carriage that turns round stops its actors (`GantryContraptionEntity.tickContraption`).
- **Train:** a carriage's actors tick after its train has moved. One that stalls holds the whole train, which goes on at the speed it had
  (`Train.tick`: `speedBeforeStall`); a carriage breaks blocks as if it were never slower than a speed of 2, bells stay silent, and the
  Roller paves along the track instead of ahead (`rules/trains/roller_paver.rs`).
- **Elevator Pulley:** the cabin's actors tick while it runs. A stalled cabin keeps its offset, but its speed
  goes on building toward the target as `getMovementSpeed`'s `prevSpeed` does, so it sets off at that speed when
  let go (`ElevatorPulleyBlockEntity.tick`). The cabin is a `PulleyContraption` (no Roller), and its Controls
  start no actor disabled (`ElevatorContraption.disableActorOnStart` is empty). A reversal of the pulley doesn't
  stop the actors (the elevator's `onSpeedChanged` doesn't call `super`).

Known differences from Create:

- Setting the structure down (a Wrench click, the pulley or gantry broken, the rotation gone) stops its actors
  first, but a **reload** of the controller starts every actor afresh.
- An elevator cabin held while it arrives doesn't ease onto its floor until it is let go. A held gantry isn't
  tested against the world's blocks (Create tests it every tick, with the structure's motion vector, even while
  it stands still).
- A structure's colliders still stop it at any solid block ahead of a leading actor: Create lets a drill, saw,
  harvester or plough through a block it can break (`ContraptionCollider.isCollidingWithWorld`); here the
  actor holds the structure still while it works, which keeps it from reaching that block.
- Contexts (`MovementContext`) live in memory, not in the structure's NBT: a reload begins every actor again
  (a half-broken block starts over). What actors collect and a Deployer's hand are saved in the structure.
- Clicks on a moving structure (doors, levers, chests, Deployers, the Controls) go to the block the player's
  line of sight meets first (`machines/structure_click.rs`, which lists what is taken).
- Hurting entities looks at the cell the actor enters; there is no collision, so `isPassengerOfSameVehicle`
  does not matter. Players are hurt but not thrown (a server mod can't move a player). Each stage makes the block's hit sound.
- The Harvester's replant is the crop at age 0 without `canSurvive`; Farmer's Delight's mushrooms are another
  mod's. The Plough's hoe needs no fake player and only tills (`HoeItem.TILLABLES`). Placement of these blocks
  takes the clicked face, not a neighbour's facing; they don't break when the wall behind them goes.
- The facing of a Deployer on a turning structure is the nearest block direction, not the exact angle.

## Sticker, Clockwork Bearing, Redstone Contact, Cart Assembler

| Block | Behaviour |
|---|---|
| Sticker | Each rise of the redstone signal toggles it; extended, it glues the block in front of it to a structure that moves (the structure takes that block along, and the block takes the Sticker if it is the one gathered: Contraption.moveBlock, BlockMovementChecksImpl); retracted, nothing is supported on its face. The head slides out and in. The Wrench turns it. Played. Differences: the signal is polled by the block entity, no hit sound or glue particles. An upright one throws back what lands on it, like a slime block (it doesn't slow who walks on it) |
| Clockwork Bearing | An empty hand assembles it: the block in front of it and what holds to it is the hour hand, and past that hand's line (the first cell in line with no block of it) a second, unglued structure is the minute hand. Turning, they show the day time (the hour hand a 12-hour dial, 24-hour or minute-hand-first with a sneaking empty-hand click that steps the setting), each chasing the time at no more than the bearing's speed; an empty hand again, the Wrench, a broken bearing or no rotation sets both down unturned. 4 su per RPM. Both hands are solid and work like any structure: seats, chests, drills, Portable Interfaces, and a Redstone Contact on one makes an alarm clock. Played. Differences: a client shows `/time set` up to a second late, a dimension other than the Overworld runs its dial 24 times faster |
| Redstone Contact | Two facing each other power each other (15 on every side but the one they face through, polled each tick); on a moving structure a contact powers the contact it faces as it passes (held until it moves on, ContactMovementBehaviour). The cabin of an Elevator Pulley uses one; the Wrench turns it and makes one that faces a column of floors an Elevator Contact. Played. Differences: polled rather than on block updates, the item doesn't turn into an Elevator Contact when placed |

### Cart Assembler and minecart contraptions

Ported (type-checked and unit-tested only, **never played**): `CartAssemblerBlock` / `CartAssemblerBlockEntity` /
`CartAssemblerBlockItem` / `CartAssembleRailType` (`machines/cart_assembler.rs`), `ControllerRailBlock`
(`machines/controller_rail.rs`), `MinecartAnchorBlock`, `MountedContraption`, the three Minecart Contraption items and the
`OrientedContraptionEntity` behaviour (`machines/minecart_contraption.rs`, `minecart_run.rs`, `minecart_view.rs`).
Rules in `rules/cart_assembler.rs`, `rules/controller_rail.rs`.

How it works: Horizon has no entity type for a mod, so the structure rides an inert chicken (the *carrier*) that is a
passenger of the vanilla minecart, kept in two attachments (`create:cart_contraption`, server; `create:cart_contraption_view`,
synced, with the collision shapes in its palette). The client draws it from the carrier's `render_living_pre` (the chicken itself
is cancelled) and works out the heading from the cart's movement; the server works out the same heading and runs the rest.

| Create | Here |
|---|---|
| `ContraptionCollider` on the `OrientedContraptionEntity` | The cart's pose (`Sample::Oriented`, the same as a train carriage's) goes to `solid::registry` every tick on both sides: mobs and items are pushed and carried by the level-tick collider, the local player after its own tick (`solid::client::player_tick_post`). The cart and its carrier are left out of the pass. |
| Actors on a cart (`tickActors`, `Carrier.Minecart`) | Drills, saws, harvesters, ploughs, deployers, rollers, funnels and the rest run through the same hook as on a piston or a bearing (`actor::tick`, `Pose::Oriented`), as do seats carrying riders. |
| `MountedStorageManager` | Chests, barrels, shulker boxes and vaults in the structure share storage as on the other controllers; actors drop into it first. |
| `ROTATE_PAUSED`, `ROTATION_LOCKED` | The actors pause while the structure turns (`rules::actors_tick`); a locked structure keeps its heading. |
| Stalling (`isStalled`, `motionBeforeStall`) | An actor that stalls holds the cart's velocity at zero and gives it back (`rules::Stall`). |
| Coupling through a contraption (`connectedCart`, `OnCoupling`, `CouplingHandler`) | A second Cart Assembler of the structure with a cart on it makes the structure span the pair: they are coupled with no player (`coupling::couple`), the heading and pitch follow the line between them, and the structure is set down only when the other cart is on a disassembling assembler too. A cart that is one end of such a structure assembles nothing. The Minecart Coupling item itself was already in (`machines/coupling.rs`). |
| The mode `ScrollOptionBehaviour` | A scroll option value box on the two sides across the rail (`Slot::CartAssembler`, shown, outlined and set like the other boxes). |
| Controller Rail `getAnalogOutputSignal` | A comparator reads the rail's `power` from its state. |
| Furnace cart fuel from storage and push (`powerFurnaceCartWithFuelFromStorage`) | Coal and charcoal are taken from the structure's storage when the fuel is low and the cart is pushed along its motion (below). |

Engine limits, exactly what Horizon lacks:

- **A minecart's NBT can't be written** (`entity_merge_nbt` refuses every kind but mobs, dropped items, armor stands and item frames),
  so a furnace cart's `Fuel`, `PushX` and `PushZ` can't be set: the Controller Rail does not set the push, and the structure's fuel is
  counted here (`FurnaceFuel`; the cart's own `Fuel` is read from its data every second) and the push is a velocity set each tick, held
  at the furnace cart's own speed. No other cart "controller" data exists (`MinecartController`): couplings stay the list saved with the level.
- **No handle on a cart's inventory**: a chest cart's chest is not joined to the structure's storage (`addExtraInventories`).
- **No entity with a hitbox of its own**: the carrier's box is a chicken's, so a click on the structure's blocks away from the cart misses
  it (the Wrench works on the cart and the chicken). Clicks on the structure's blocks (seats, chests, levers, the Controls, a Deployer) are
  routed by the player's look (`structure_click.rs`).
- LAN guests standing on a structure in the air are kicked after 80 ticks ("floating too long"), as on the other controllers.
- Hoppers don't reach a cart's structure through a Portable Storage Interface; funnels, arms and the rest do.
- Not ported: the dispenser and the Deployer picking a cart up or placing the
  item, and the structure's own block animations.
- Unverified: that the pose starts where the anchor should be (`CARRIER_LIFT`, in `machines/minecart_view.rs`, also what the collider uses),
  that `render_living_pre` is heard for a mob that rides, that the game's rail movement keeps a cart whose velocity is set on its track.
