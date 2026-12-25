# Trains, parts 1 to 5: the rules foundation, stations, navigation, schedules, the train itself, the display data, the relocator, cargo, passengers, doors and what the client draws

Pure rules (no game types) for Create 6.0.10's train system, ported from
`create-java-src/src/main/java/com/simibubi/create/content/trains/`. Tests sit beside each file.
Part 1 is the track side; part 2 (the next three rows) is stations, navigation and schedules; part 3 (the last
rows) is the train: carriages, ticking, the manager's train half, assembly, targeting and observers. Part 4 (the last
four rows) is what rides in it: cargo, seated passengers and conductors, handing over a Schedule, and the doors.
Registered through `tools/gen_modules.py`, which now also lists a rules folder with a `mod.rs`.

## Ported

| File | Java source | What |
|---|---|---|
| `vec.rs` | `Vec3`, `Mth`, Catnip `VecHelper`, `AngleHelper.deg` | vector maths, `bezier`, `bezierDerivative`, `intersect` (by plane), `slerp`, `intersectRanged` |
| `track_shape.rs` | `track/TrackShape.java` | shapes, axes, normals, mirror, rotate, portals |
| `bezier.rs` | `track/BezierConnection.java` | handles, length, step table, `getPosition`, `incrementT`, `getNormal`, bounds, segment iterator, `rasterise`, `secondary`, item costs |
| `placement.rs` | `track/TrackPlacement.java` (`tryConnect`) | curve validity: min radius, angles, S curves, slopes, extents, every error key |
| `graph.rs` | `graph/TrackNodeLocation`, `TrackNode`, `TrackEdge`, `EdgeData`, `TrackEdgeIntersection`, `EdgePointType`, `EdgePointStorage`, `signal/TrackEdgePoint` | node rounding, edge length/direction/`canTravelTo`/position/crossings, edge point lists |
| `network.rs` | `graph/TrackGraph`, `graph/EdgePointManager`, the track half of `GlobalRailwayManager` | add/remove nodes and edges, crossings, join (`transferAll`) and split (`findDisconnectedGraphs`), points |
| `propagator.rs` | `track/TrackPropagator`, `ITrackBlock` (discovery) | placing/breaking track updates the graphs; node validity |
| `travelling_point.rs` | `entity/TravellingPoint` | stepping along edges, junction selectors (random, follow, steer), edge point/turn/portal listeners |
| `signal.rs` | `signal/SignalBoundary`, `SignalEdgeGroup`, `EdgeGroupColor`, `SignalPropagator` | signal blocks (group propagation), occupancy, colours, signal state ticks incl. cross signals |
| `station.rs` | `station/GlobalStation`, `station/StationBlockEntity` (assembly), `infrastructure/config/CTrains` | the station edge point (name, assembling, nearest train, `reserveFor`, `getPresentTrain`, `getImminentTrain`, `canApproachFrom`); assembly scan (`refreshAssemblyInfo`), `isValidBogeyOffset`, assembly direction, wheel point offsets and placement on the graph, every `train_assembly.*` error key |
| `navigation.rs` | `entity/Navigation`, `graph/DiscoveredPath`, `Train.Penalties`/`getNavigationPenalty` | Dijkstra `search` with Create's penalties (red signals, stations, other trains) and octile estimate, `findPathTo`, `findNearestApproachable`, `startNavigation`, `cancelNavigation`, `navigateOptions`, and `tick` (signal scouting with cross signal chains, reservation, braking and curve speeds) |
| `schedule.rs` | `schedule/Schedule`, `ScheduleEntry`, `ScheduleRuntime`, `condition/*`, `destination/*` | the 5 instructions and 9 wait conditions as data with their evaluation and `start`, `ScheduleRuntime` (state machine, cooldown, predictions) |
| `bogey.rs` | `bogey/BogeySizes`, `AbstractBogeyBlock`, `StandardBogeyBlock` | sizes (small 6.5/16, large 12.5/16), wheel point spacing 2, radius, track type, upside down, single-bogey rule |
| `carriage.rs` | `entity/Carriage`, `CarriageBogey`, `TrainCargoManager` (counters) | `travel` (wheels follow each other, stress between bogeys, front/back listeners), anchors per dimension (`updateContraptionAnchors`, pivots, cutoff), `getAnchorDiff`, bogey stress/dimension, cargo version and idle ticks, fuel slots |
| `train.rs` | `entity/Train`, `TrainStatus`, `TrainMigration` | `Train` implementing `NavTrain` and (via `ScheduleCtx`) `ScheduleTrain`; `tick` (passive slowdown, derailed slowdown, stalls, carriage stress and speed, blocked / high stress / derail, `updateNavigationTarget`), `earlyTick`, signal listeners (`occupy`, reserve, observers, arrival at a station), `collectInitiallyOccupiedSignalBlocks`, collisions (`findCollidingTrain`, `crash`), detach/reattach (`TrainMigration`), `canDisassemble`, disassembly placement, `burnFuel`, `maxSpeed`/`acceleration` from the config, `TrainStatus` messages |
| `railways.rs` | `GlobalRailwayManager` (train half), `TrackGraph` train hooks, `SignalPropagator.notifyTrains` | trains list, moving/waiting lists and tick order, group occupancy reset each tick, invalid trains dropped, graph events applied to trains (node removed, node/graph transferred, signal blocks stale), `disassemble_train` |
| `assembly.rs` | `StationBlockEntity.assemble` (second half), `enterAssemblyMode`, `tick` | carriages and `Train` from scanned bogeys and the glue's contraption results (spacing, two bogeys per carriage, `single_bogey_carriage`, `not_connected_in_order`, `no_controls`, `nothing_attached`), `add_assembled_train`, re-navigation when a station enters assembly, a station's train presence |
| `targeting.rs` | `track/TrackTargetingBehaviour` | `createEdgePoint` from a graph location: rotated-block direction flip, coexistence, merging a second signal, point placement for signals/stations/observers, `destroy` |
| `observer.rs` | `observer/TrackObserver`, `SingleBlockEntityEdgePoint` | activation (8 on keep-alive, counted down in both tick phases), filter, current train; `PointData::Observer` in `graph.rs` |
| `graph_helper.rs` | `graph/TrackGraphHelper`, `track/TrackTargetingBlockItem.withGraphLocation`, `OverlapResult` | the graph location of a track block and a direction (centre on a node; between two nodes, walking to them), of a point on a curve, and the overlap check of a new edge point |
| `edge_blocks.rs` | `signal/SignalBlock`, `SignalBlockEntity`, `observer/TrackObserverBlock(Entity)`, `station/StationBlock(Entity)`, `StationEditPacket`, `track/TrackTargetingBlockItem`, `AbstractBogeyBlock` | signal lights (`enterState`, the 15-tick hold off red, the power report, the type follow, the 4-tick power release), observer power, station edits and `/station`, the train presence picture, the assembly area, the bogey click (`trackClicked`), the targeting item's reach, the English of the messages |
| `schedule_nbt.rs` | `schedule/Schedule`, `ScheduleEntry`, `ScheduleInstruction`, `ScheduleWaitCondition` (`write`, `fromTag`, each one's `data` keys) | a schedule as an NBT tree (`create:train_schedule`) |
| `schedule_edit.rs` | `schedule/ScheduleScreen` (its edits), `ScheduleItem.appendHoverText` | `/schedule`: the stops and conditions as commands, a new stop's defaults, summaries and the tooltip |
| `carriage_pose.rs` | `entity/Carriage.java` (`DimensionalCarriageEntity.alignEntity`), `CarriageContraptionEntityRenderer`, `OrientedContraptionEntity.applyLocalTransforms`, `CarriageBogey.updateAngles`, `bogey/StandardBogeyRenderer` | a carriage's yaw and pitch from its rotation anchors, the draw operations of the carriage and of each bogey, the bogey angles and wheel turn, the standard bogeys' pieces, and the pose news a client runs on (`Motion`) |
| `carriage_contraption.rs` | `entity/CarriageContraption.java`, `AbstractBogeyBlock.getStickySurfaces` (in `contraption::search`) | what a carriage's blocks are: bogeys, the second bogey, Train Controls facing, conductor seats, the Blaze Burners that conduct (`blockConductors`), `assemble`'s verdict and errors |
| `train_nbt.rs` | `Train`, `Carriage`, `CarriageBogey`, `TravellingPoint`, `Navigation`, `ScheduleRuntime` (`write` / `read`), `TrackNodeLocation.write` | a train as an NBT tree and back against the rebuilt graph |
| `train_controls.rs` | `CarriageContraptionEntity.startControlling` / `control`, `ControlsServerHandler`, `ControlsHandler`, `ControlsUtil`, `TrainStatus` | driving by hand: the held keys with their 30-tick keepalive, `control` (target speed, steering, approaching a station, the prompts), the train status lines |
| `display.rs` | `display/GlobalTrainDisplayData`, `displayLink/source/{StationSummary,TrainStatus}DisplaySource`, `ObservedTrainNameSource`, `ScheduleRuntime.getWaitingStatus` and each condition's `getWaitingStatus` | the departure board's table (`refresh` from every train's `submitPredictions`, `prepare` by glob filter and sort), the station summary's rows and flap layout, the train status line (only while the train waits at the station), the observed train's name, the English of every waiting status |
| `relocator.rs` | `entity/TrainRelocator`, `TrainRelocationPacket` | `relocate` (the probe walking the wheels back from the clicked spot, blocked by the end of the track, a portal or another train; then the train takes its places, forgets its signals and destination, and stops), the session's checks and messages |
| `train_cargo.rs` | `TrainCargoManager`, `MountedStorageManager` (`initialize`, `canUseForFuel`, `isExposed`), `Train.burnFuel` (the container item) | what a carriage's chests, barrels, shulker boxes, vaults and tanks hold, sorted into the items, fluids and fuel slots the schedule conditions and `burnFuel` read; the version / idle ticker change detection; taking one fuel item out (and putting its bucket back) |
| `train_passengers.rs` | `CarriageContraptionEntity.checkConductors`, `Train.countPlayerPassengers`, `SeatBlock.canBePickedUp`, `SeatInteractionBehaviour.handleEntityCollision`, `AbstractContraptionEntity.addSittingPassenger` | the conductor sides from the burners and the seated mobs, the players seated, who a seat picks up, who gives way to whom, whether a mob touches a seat |
| `schedule_hand.rs` | `ScheduleItem.handScheduleTo`, `ScheduleItemEntityInteraction`, `ConductorBlockInteractionBehavior`, `EntityHats.shouldRenderTrainHat`, `BlazeBurnerMovementBehaviour.shouldRenderHat`, `BlazeBurnerRenderer.renderShared` (the hat) | the decisions of handing a Schedule to a seated conductor or a Blaze Burner (apply, deny, resume, take back), their messages, and when the Train Hat is worn and where it sits on a burner |
| `mail.rs` | `GlobalStation.runMailTransfer`, `GlobalPackagePort`, `StationBlockEntity.attachPackagePort`, `PackagePortPlacementPacket`, `PackagePortTargetSelectionHandler.validateDiff` | packages between carriages and a station's Postboxes (import what isn't for the port, export what matches, offline buffer and `primed`, a Creative Crate voiding), the range checks |
| `portal_track.rs` | `AllPortalTracks`, `PortalTrackProvider`, `TrackBlock.connectToPortal` / `updateShape` / `getConnected` (bound half), `BlockUtil.getLargestRectangleAround`, `PortalShape.getRelativePosition` | portal integrations, the exit of a portal track (vanilla destination rebuilt from Horizon's port of it), the link plan with its failures and English, the survival check, the bound ends that join two dimensions |
| `portal_cutoff.rs` | `CarriageContraption` (`isHiddenInPortal`, `atSeam`, `withinVisible`), `CarriageContraptionEntity.isLocalCoordWithin`, `DimensionalCarriageEntity.updatePassengerLoadout` / `dismountPlayer` | what of a carriage a portal hides, the seam slice, which passengers sit down or are put off, where a player goes |
| `train_doors.rs` | `DoorControl`, `DoorControlBehaviour`, `SlidingDoorMovementBehaviour`, `DoorMovingInteraction`, `SlidingDoorBlock.isDoubleDoor`, `StationEditPacket` (door control) | the six door modes (matching, saved name, English), the five Train Doors, `getDoorFacing`, `shouldOpen` / `shouldUpdate` / `tickOpen` / `toggleDoor`, the click on a door in a carriage; `edge_blocks.rs` carries the station edit and `/station doors` |
| `track_overlay.rs` | `TrackBlock.prepareTrackOverlay` / `prepareAssemblyOverlay`, `TrackTargetingBehaviour.render`, `TrackTargetingClient.render`, `StationRenderer` (the flag, the assembly spots), `StationBlockEntity.flag`, `TrackBlockOutline.pickCurves` / `drawCurveSelection`, `TrainRelocator.relocateClient` (the preview lines), `CurvedTrackSelectionPacket` | a pose stack as a chain of operations (`Chain`, `Affine`), the edge point marker's pose on a straight block or a curve segment, the assembly spots and their colours, the flag's lerp, model choice, wiggle and angle, the cursor's ray against a curve's segments and the outline of the one it hits, the preview's lines, and the wire formats of the client's hover, the server's preview and a click on a curve |
| `train_hat.rs` | `CreateHatArmorLayer.render`, `TrainHatInfo`, `EntityHats` | the operations that lay the Train Hat on a head (`translateAndRotate` to the head, the head cube's top, the hat's scale, flip, sink and tilt), for the humanoid, villager and illager heads |

Design: Java object references become ids (`NodeId`, edge = `(from, to)`, point = `(type, uuid)`).
`RailNetworks` is `GlobalRailwayManager`'s graphs + signal edge groups; whatever Java does to trains
and to the sync layer is pushed as a `RailEvent` for later code to drain. Ordered maps replace Java's
hash maps, so "any" becomes "lowest"; UUIDs come from a counter in `RailNetworks`.

Part 2 design: the train is not in the crate. `station.rs` takes a `TrainStates` (does the train exist, its
station, whether it navigates, its distance), `navigation.rs` a `NavTrain` (carriage points, conductors,
speed, status) plus `OtherTrain`s for the penalties, `schedule.rs` a `ScheduleTrain` and a `ConditionWorld`.
The later `Train` implements them. A station is `PointData::Station` in `graph.rs`.
`Navigation::tick` takes the graph out of `RailNetworks` for the tick (so signal groups can change while the
scouting point reads it) and puts it back. `JavaPriorityQueue` reproduces `java.util.PriorityQueue` so ties in
the frontier break as in Java.

Part 3 design: `Train` owns its `Navigation` and `ScheduleRuntime` but takes them out of itself for the length of
a call into them (`with_navigation`, `with_runtime`); whatever they ask of the train that Java answers from the other
one (`runtime.paused`, `transitInterrupted`) is a copy or a queued flag, applied when the call returns. `ScheduleCtx` is
the `ScheduleTrain` (train + navigation + networks + the other trains + a `TrainWorld`). `TrainWorld` is what the
train asks of the game (day time, redstone, loaded dimensions, package ports, passengers, conductors, item filter
matching); `TrainEvent` is what it tells the game (explosions, crashes, mail transfers, entity management, fuel items
used, removed trains). While the wheels move the graph is out of the networks so the signal groups can change under
the listeners; the arrival at a station is finished (`runtime.destinationReached`, mail transfer) right after the
carriage that arrived, and a collision is applied (both trains crash) after the graph is back, ending the tick as
Java's `if (graph == null) return` does. The first carriage ticked in speed order is the one checked for collisions,
as in Java.

## Not in the Java tree / unverified

- Catnip (`VecHelper`) is not in `create-java-src`. `bezier`, `bezierDerivative`, `intersect`, `slerp`
  follow the existing `create-horizon-ola` port and the calls Create makes. `intersect_ranged` is
  reconstructed from how `TrackEdge.getIntersection` uses it; check it when Catnip is available.
- `Mth.atan2` is a lookup-table approximation in Minecraft; `f64::atan2` is used.
- Java quirk kept: `SignalPropagator.onSignalRemoved` discards the result of `sidesToUpdate.map`.
- Part 2: station and address globs use `rules/package.rs`'s `Glob`, itself reconstructed from Catnip's `Glob`.
- Java quirk kept: in `search`, a station found while expanding an edge is reported twice, and the second
  report (when the edge is polled) passes `penalty` alone as the cost, so `DiscoveredPath.cost` excludes the
  distance. `findPathTo` overwrites its result with the second.
- Where Java walks a `HashMap` (a node's connections, other trains, chained groups) the order is by node/group id.
- `ScheduleRuntime.destinationReached` indexes `predictionTicks` without a bounds check in Java; here an index
  out of range is skipped.
- The `JavaPriorityQueue` tie order was written from `java.util.PriorityQueue`'s `siftUp`/`siftDown`; the tests
  check the order of keys, not of ties.

- Part 3: `VecHelper.intersectSphere` (Catnip, used by `TrainMigration` and the collision test's fallback) is
  reconstructed (far intersection of the line with the sphere); check it when Catnip is available.
- Part 3: `Carriage.travel`'s portal listener only has the per-dimension pivots to compare with; portals between
  dimensions (`findPivot`, `pivoted`, cutoffs) are ported but not exercised by tests.
- Java quirk kept: `Train.forEachTravellingPointBackwards` reuses `trailingBogey.leading()` for "inside 2nd bogey";
  `TrackObserver.tick` ignores `preTrains` and so counts down twice a game tick (kept alive: 4 ticks).
- Part 3: deviations are noted in `train.rs`'s header; the order of Java's `HashMap` walks (trains, graphs for
  migration) is by id here.
- Part 3: `TrackGraph.removeNode`'s train detach needs the removed edges (the networks' `TrainsOnNodeRemoved`
  event now carries them); `TrainMigration` is built from those.
- Part 3: the cargo (items, fluids, fuel, packages) is plain data the glue keeps current in `CargoState`; filters are
  matched by `TrainWorld::item_matches`, `FilterItemStack`'s real matching is the glue's.
- Part 3 tests run trains on straight lines; curves, junction selection by the navigation and signals on the track
  are covered by the earlier parts' tests, not repeated with a whole train.

## Left out of part 4

- **Cargo**: the Depot, Toolbox, Creative Crate and fallback (other mods') storages (`MountedItemStorageType`s other than the
  chest / simple / vault types), the Creative Fluid Tank, `SyncedMountedStorage` packets to clients, the storage's contents
  changing by anything but fuel burning and clicks (no Portable Storage Interface on trains, no Packager at a station), mail
  transfer (`runMailTransfer`). `changeDetected` is a diff of the contents every 20 ticks, not a call on each move.
- **Passengers**: seating by lead (`SeatBlock.getLeashed`), seating when a mob walks onto a seat in the world, the
  `#c:capturing_not_supported` tag (NeoForge's, not in the data), `seatHostileMobs` (on), `TamableAnimal` sitting, a rider's
  dismount place (`ContraptionDismountLocation`), the seat mapping packet (`ContraptionSeatMappingPacket`).
- **Conductor hat**: drawn on mobs since part 5 (below); a carriage's Blaze Burner head isn't drawn in the structure at all (its
  `renderInContraption`), so there is still no hat to put on it. `TrainHat` in a burner's data isn't read either.
- **Doors**: `SlidingDoorBlockEntity`'s animation and `VISIBLE` (the doors here swing), the elevator contact's door control
  (`ElevatorContactBlockEntity.doorControls`) and `getElevatorDoorControl`, the double-door neighbour of a platform's sliding door,
  the station screen's door widget (`DoorControl.createWidget`: `/station doors` stands in), `ContraptionDisableActorPacket`.

## Left out of part 1

NBT/packet reading and writing, `DimensionPalette`, `TrackGraphBounds`, `TrackGraphVisualizer`,
`TrackGraphSync`/`TrackGraphHelper`, render transforms (`SegmentAngles`, `GirderAngles`), tilt
(`TrackBlockEntityTilt`, `yOffsetAt`), the placement inventory/pavement bookkeeping
(`placeTracks`, `paveTracks`), `TrackBlock`/`ITrackBlock` block-state specifics (the glue implements
`TrackWorld`), `AllPortalTracks`.

## Left out of part 2

NBT/packet reading and writing everywhere (`GlobalStation`, `Navigation`, `Schedule*`, `StationEditPacket`),
`GlobalStation.runMailTransfer` and the package ports' offline buffers (items), the contraption half of
`StationBlockEntity.assemble` (carriages, `CarriageContraption`, `Train`), `TrackTargetingBehaviour`,
`TrackObserver`, schedule screens/titles/summaries/icons/waiting status texts, `ScheduleItem`,
`DestinationSuggestions`, hats.

## Left out of part 3

NBT/packets for trains and carriages, `Carriage` entity handling (`manageEntities` beyond reporting the dimensions,
passengers, `alignEntity`, `createEntity`), `CarriageBogey.updateAngles`/`updateCouplingAnchor` (rendering), honking and
steam, advancements except the red-signal event, `CarriageContraption` (blocks, actors, storage, seats), bogey styles,
the station block's states and `StationEditPacket`, `TrackGraphHelper.getGraphLocationAt` (reads track blocks),
`TrackTargetingBehaviour`'s rendering and `transform`'s structure transform, `RailwaySavedData`.

## Glue part 1: the track (merged with this folder's rules; not played)

Content `create:track` (`tools/content/track.py`: `shape` and `turn` as Create's blockstate names them, shapes clipped to the
cell, the sequenced assembly recipe, the tags), the rules `track_block.rs` (`TrackBlock`, `ITrackBlock` defaults,
`TrackBlockItem.select`, `TrackPlacement.placeTracks`, messages) and `track_render.rs` (`TrackRenderer.getModelAngles`,
`BezierConnection.SegmentAngles`), and the glue in `mod/src/machines/`: `track.rs` (the block, `Connections` in the block
entity as Create saves them, `TrackWorld` over the host, one `RailNetworks` per dimension in a static, queued
add/remove at the level tick, the break hook, a sweep for vanished blocks, the level attachment `create:track_network`
that keeps a world token and the track positions: the graphs are rebuilt from those on load), `track_item.rs` (the two-click
curve flow, the selection as the component `create:track_connecting_from` plus the glint, written at the inventory tick)
and `track_draw.rs` (the curve's ties and rails with the `tie`, `segment_left` and `segment_right` partial models, kept).

Not ported in this part: `TrackBlockEntityTilt` (slope smoothing, `yOffsetAt` is 0), portal tracks, the girder on a curve,
pavement, the sprint-maximised turn, the placement preview and overlay, `FakeTrackBlock` (the map marker), wrench pick-up
of a curve's items, `getRequiredItems`, `CurvedTrackInteraction`/`TrackBlockOutline` (selecting a curve with the cursor),
saving the graphs themselves (only the positions are saved), `TrackGraphSync` to clients, `getBogeyAnchor`.
A block put down by `setblock` or a structure is not in the graph until the sweep or a neighbouring change finds it; there
is no hook for `onPlace`.

## Glue part 2: stations, signals, observers, bogeys, the schedule item (not played)

Content (`tools/content/`): `track_station.py`, `track_signal.py`, `track_observer.py`, `bogey.py` (the two bogeys, with the
Train Casing and its item application) and `schedule.py`; Create's datagen recipes, loot and lang. Art comes from the player's
jar (blockstates, `block_entry_signal`..., the indicator partials). The glue, in `mod/src/machines/`: `train_net.rs` (the track
questions the rules ask, `TrackTargetingBehaviour`'s data and its edge point, the sweep that removes the point of a lost block
entity, the tick of the graphs' points), `track_target.rs` (the item: pick a spot on the track, place the block), `track_station.rs`,
`track_signal.rs`, `track_observer.rs` (the cargo filter is a value box: `Slot::TrackObserver` and its row) and `schedule.rs`.
Each block entity ensures its point in `RailNetworks` every tick and keeps the saved form (`Id`, `TargetTrack`, `TargetDirection`,
the station's `StationName`), so the points come back after a load although the graphs aren't saved.

Differences from Create, and what's missing (the module headers have the details):
- No station, assembly or schedule screens: `/station` and `/schedule` stand in, and a right click prints the state.
- **Assembly stopped at the track in part 2**: the scan, the bogey clicks, the errors and the wheel points on the graph; part 3 (below)
  gathers the carriages and makes the train, with disassembly, the station's train presence and the auto-schedule slot.
- (Part 5 drew the overlays, the flag and the assembly spots, and made a point on a curve selectable.) The bogeys' wheels aren't
  drawn here; no door controls, display sources, map markers, computer behaviour, package ports (see parts 4 and 4b for what came later).
- The graphs' points ticked in `train_net.rs` in part 2; `Railways::tick` owns them since part 3 (`trains.rs`).
- The track-clicks of an assembly area are `use_item_on` on the track block (`TrackBlock.useItemOn`).

## Glue part 3: trains exist and run (not played)

The glue, in `mod/src/machines/`: `trains.rs` (the railways of each dimension ticked every level tick: `Railways::tick`, its
`TrainEvent`s applied, each carriage put where its wheels are; the trains saved in the level attachment `create:trains`
and read back once their track is back; `/train`), `train_assemble.rs` (the second half of `StationBlockEntity.assemble`
and `Train.disassemble`), `train_draw.rs` (the carriage anchor block entity and its drawing), `train_controls.rs` (the keys
of a driving player) and the pieces in `track.rs` (the `Railways` kept beside the graphs, `dimension_name`),
`track_station.rs` (assembling, the train presence's comparator output, the auto-schedule slot), `schedule.rs`,
`structure_click.rs` (a click on a carriage's Train Controls) and `solid/` (a carriage is a solid structure).
Content (`tools/content/train_controls.py`): the Train Controls (`create:controls`) and the carriage anchor block.

- **Assembling** (`/station assemble`, or the station's assemble step): each carriage is what `Contraption.searchMovedStructure`
  finds from its bogey (`rules::contraption::search`, the bogey's sticky sides added); `assemble_train` checks it; the blocks leave
  the world as a pistons' structure does (`capture`, `remove_from_world`) and are kept in the carriage's runtime; the `Train` joins
  the dimension's `Railways` standing at the station (`add_assembled_train`). A failed assembly changes nothing.
- **Disassembling** (`/station disassemble`): `Railways::disassemble_train` (every carriage level and square to the track), each carriage set
  down by `place_in_world` turned by `-yaw + initialYaw`; the station remembers the name for the next assembly; the schedule goes back
  to the player or the station (`dropSchedule`).
- **Running**: `Railways::tick` from `level_tick_post`; `train_net.rs` no longer ticks the points. `updateContraptionAnchors` and the
  pose (`alignEntity`) are worked out each tick from the wheels. A crash's explosion is a flash and a sound (Horizon has no `explode`).
  Status lines (`TrainStatus`) go to the owner in chat.
- **Drawing** (why a block entity in an invisible block): Horizon has no entity a mod can draw (a general entity type, declared with
  `declare_general_entity`, has a record, a payload and a tick, and no renderer), so each carriage has an anchor
  (`create:carriage_anchor`: no shape, no item, an empty model) that `trains.rs` keeps in an air cell within six blocks of the carriage
  and moves when the carriage gets far from it. The anchor's block entity holds the structure and the pose; its draw hook turns and moves
  what it draws each frame (`translate` and `rotate_about`, never `keep()`, as a moving piston is drawn) and widens its render box. The
  other routes were worse: a block entity at a fixed place (the station, the track under it) can't be drawn once the train is further
  than the view of block entities, and a display entity per block is per viewer, unsaved and a packet per block. The pose goes out as
  news (position, velocity, yaw and pitch and their rates, the game time) every other tick while the carriage moves and once when it
  stops, and the client runs it on for at most six ticks. The update tag is the whole block entity data, structure included (a mod can't tell
  a chunk being sent from a block change), about a kilobyte per carriage per news.
- **Bogeys** are drawn from their wheel angle with `StandardBogeyRenderer`'s pieces (two shafts, the frame and wheels; the large one with its drive,
  belt, piston and pin), under `translateBogey`'s operations; the bogey blocks themselves are part of the structure.
- **Solid**: a carriage's anchor is a controller of `solid/` (`Sample::Oriented`, `Rotation::Oriented` of the collider): entities are pushed,
  carried and held up by it, and the local player's pass (`solid::client`) collides with it. Clicks on a carriage's blocks work through the structure click
  (`structure_click.rs`: levers, doors, deployers, storage): a click on the Train Controls starts a drive. A click on a seat seats the
  player: the carriage's tick moves the rider's marker with the seat (`trains::carry_riders`, the same `StructurePose` the solid module
  uses; seats keyed by `trains::seat_key`, not the moving anchor), and disassembly puts riders back on the seat blocks it places.
- **Controls**: a click on the Train Controls of a carriage, or `/train drive` near it, starts driving; the client takes the movement keys and
  sends the six keys (`create:train_controls`, a keepalive every 5 ticks), the server holds each key 30 ticks (`HeldKeys`) and runs
  `train_controls::control` each tick; sneaking stops it. The click takes the
  controls clicked, the command the nearest ones. The driver's display (`rules/trains/train_hud.rs`, `TrainHUD`): the speed bar, the throttle
  the scroll wheel sets, the prompts (`Arrived at`, `Departing from`, the approach bar) and the arrow for the forward key, drawn over the
  experience bar's layer (`gui_layer_post`); the levers of the controls held move (`ControlsRenderer`). The arrow's picture is Ponder's, which
  isn't in Create's own assets: ours is a plain arrow of the same size.
- **Schedules**: `/train schedule` gives the held Schedule to the nearest train, a Schedule right-clicked into the station (empty hand while
  sneaking takes it out) is the auto-schedule slot and starts `ScheduleRuntime` on a train that arrives (`applyAutoSchedule`);
  `/train conductor` says a driver is aboard (Create's seated villager or blaze burner: no mob can sit on a seat here).

Differences and gaps (what is *not* Create):
- No carriage entities: no particles (sounds, steam and honking are glue part 7), no couplings between carriages drawn (passengers, conductors and
  cargo are part 4, below; `/train conductor` is still there as a stand-in driver).
- No mail transfer (the cargo itself is part 4).
- The anchors' light is the anchor cell's; the bogeys' belt texture doesn't scroll; the Controls' lever and cover are still.
- A train in a chunk nobody loads still runs (Create stalls a train a player rides into unloaded chunks); trains don't cross dimensions.
- After a load a train waits (60 ticks, then every second) for the graph its wheels name and for the stations' and signals' points; a train
  whose track never comes back stays as the saved anchors draw it. The graphs are still rebuilt from the track blocks.
- The first full run of trains in game has not been done: see HANDOFF.md for what to check.

## Glue part 4: what the trains tell the world, and putting a train back (not played)

Rules in `display.rs` and `relocator.rs`; the glue, in `mod/src/machines/`: `train_display.rs` (the table of predictions refreshed
every 100 ticks per dimension, the stations that ask their Display Links to write, the three readers), `train_relocate.rs` (the
Wrench session), and the changes in `display_link.rs`, `display_link_source.rs`, `flap_display.rs` and `track_observer.rs`.

**Display sources** (`AllDisplaySources`: `station_summary`, `train_status` on `create:track_station`, `observed_train_name` on
`create:track_observer`): `rules::display_link::Source` has three more variants, found by `sources_for`, with the saved ids
`create:station_summary`, `create:train_status` and `create:observed_train_name`.
- **Station summary**: a flap-display-only source (`provideText` is `EMPTY`, so a sign or lectern gets one empty line). Its rows are
  `display::station_summary_rows` (minutes, unit, train, title and, when the filter has a `*`, the platform) and its layout
  `station_summary_layout` (`StationSummary<name column><has platform><platform column>`), which needed the board's width: `load_flap_layout`
  now takes `x_size`. The filter starts as the station's name (`populateData`, taken when the source is chosen) and is set with a
  **name tag**; the two column scroll inputs (`NameColumn` 0 to 73, `PlatformColumn` 0 to 16) are one option the Wrench steps through
  (`display::LAYOUTS`: 50/3, 25/3, 73/3, 50/0, 50/6, 0/3).
- **Train status**: the waiting status of the train standing at the station (`getPresentTrain`), empty unless it has a running schedule
  waiting at a stop that isn't the last of a non-cyclic one. "Players Seated" shows 0 passengers (no carriage entities).
- **Observed train name**: the train the observer's edge point is activated by (`TrackObserver.getCurrentTrain`), refreshed every 400
  ticks (and when the observer's power changes: `track_observer.rs` now calls `display_link::notify_gatherers`, `DisplayLinkBlock.notifyGatherers`).
- A station whose train's runtime has `displayLinkUpdateRequested` writes its links the same tick (`StationBlockEntity.tick`).

**GlobalTrainDisplayData**: `refresh` runs for every train with an unpaused schedule that isn't derailed and has a graph, through a
`ScheduleCtx` on the train itself. One table per dimension's `Railways` (Create has one for the manager); the HashMap's order between
predictions that tie is the destination's order here.

**TrainRelocator**: `/train relocate` with a Wrench in hand starts it on the nearest train, and so does a Wrench click on a carriage that no
block of it takes (part 5: `structure_click.rs` -> `train_relocate::carriage_wrenched`); the next Wrench click on a piece of track puts the
train there (`getNearestTrackAxis` from the look, `getGraphLocationAt`), a sneak-click or putting the Wrench away ends it. A failed click says
"Cannot relocate Train to here". The session ends when the train moves (`cannot_relocate_moving`). A derailed train's graph is none, so
(as in Create) only other derailed trains count as in its way. Part 5 added the preview and clicking a curve (below).


**Map markers** (`StationMarker`, `StationMapData`, `MapItemSavedDataMixin`, `StationMapDecorationRenderer`) are **not ported**. Horizon does
have map decorations: the client hook `map_decorations` (`MapInfo` with the map's id, centre, scale and dimension, and a `MapDecoration` of a
sprite, half-pixel position and rotation, drawn every frame), `map_decoration_types` (a registered type is drawn from an item's
`minecraft:map_decorations` entries) and `level_map_data` (read only). What it can't do: (1) a decoration has no text, and Create draws the
station's name under the icon; (2) "nothing is saved in the map", where Create toggles the marker in the shared `MapItemSavedData` (every copy
of the map sees it) and prunes it when the station changes (`checkStations`), so the markers would live in a mod attachment keyed by the map id
and be sent to every client, or in each stack's component (per copy); (3) the icon is `assets/create/textures/map/decorations/station.png`
of the jar, which would have to be imported at build time as an atlas sprite whose name couldn't be checked without the game. The maths
(`addStationMarker`'s 63 pixel window and `(int)(local * 2 + 0.5)`, `toggleStation`) is small once those are decided.

## Glue part 4b: cargo, passengers, conductors, doors (not played)

Glue in `mod/src/machines/`: `train_cargo.rs`, `train_riders.rs`, `train_doors.rs`, and small additions to `trains.rs` (the tick, the
world's questions, the queries the others ask), `seat.rs` (mobs on a carriage's seats), `structure_click.rs` (the Train Door and the
conductor's burner), `track_station.rs` (the station's door control) and `burner.rs` (`furnace_burn_time`, `fuel_remainder`).

- **Cargo**: each carriage's `CargoState` is made to match its structure's storage blocks (`portable_interface_storage`'s reading of
  `Items` and `TankContent`) every 20 ticks and after a burn. `TrainEvent::FuelConsumed` takes one item out of the structure's fuel slot,
  puts a bucket back for a lava bucket, and writes the structure to the anchor so what clicks changed isn't lost. Burn times come from
  the item's `minecraft:cooking_fuel` component (or the short vanilla list `burner.rs` has).
- **Passengers**: a click on a carriage's seat seats the player (the old guard that kept carriage seats empty is gone). Every 5 ticks a
  living mob touching a carriage's seat sits on it (`seat.rs`'s marker and `/ride`, with the mob's entity id), unless the seat has
  someone; a player replaces a mob. `trains::build_world` answers `checkConductors` and `countPlayerPassengers` from the riders, so
  a mob on a seat in front of Train Controls (or a lit Blaze Burner there) lets the train run its schedule without `/train conductor`
  (still there, as a stand-in).
- **Handing over a Schedule**: right-click a seated mob with a Schedule (main hand): the train takes it when the seat is in front of
  controls (else `Conductor needs to sit in front of a Controls block`); an empty hand takes it back, or resumes a paused train. Clicking
  a Blaze Burner in front of the controls (on a carriage) does the same.
- **Doors**: the five sliding doors (`andesite`, `brass`, `copper`, `train`, `framed_glass`) in a carriage open when the train
  stands at a station whose door control allows that side (`/station doors <all|north|east|south|west|none>` on the station last clicked;
  the mode is the station's `DoorControl`), and close when it leaves; the door of a platform in front of them is opened too. A click on a door
  in a carriage toggles it (and its double-door neighbour).

To check in game: seat a villager (or any mob) on a carriage's seat next to Train Controls by walking it onto the seat or pushing it,
give it a Schedule, watch the train run; put coal in a chest of a carriage and watch the fuel go (`/train info` speed with and without
fuel: `poweredTrainTopSpeed`); a Schedule with a "cargo threshold" condition; train doors opening at a station, only on the chosen
side; a Blaze Burner next to Train Controls (assemble first) taking and giving back a Schedule; a player sitting on a carriage seat counting
for a "players seated" condition.

## Glue part 5: what the client draws (not played)

Rules in `track_overlay.rs` and `train_hat.rs` (and `relocator::preview`); glue in `mod/src/machines/`: `train_overlay.rs` (the client's half of
the edge point items, the curve under the cursor and the relocation preview), `train_hat.rs` (the hat layer), and changes in `track_target.rs`,
`train_relocate.rs`, `structure_click.rs`, `track_station.rs`, `trains.rs`, `seat.rs`, `track.rs` and `lib.rs` (the new API's client hooks).

- **Held item**: with a Station, Signal or Observer in the main hand, the track under the cursor (or the spot the item already picked, or a curve
  segment) shows the overlay model (`block/track_overlay/{station,signal,observer}`) at `1 + 1/16` scale, as `TrackTargetingClient.render`
  does: `client_tick` works out the spot, checks it with `withGraphLocation` where the client can read the graphs and keeps the pose,
  `submit_custom_geometry` draws it as a model instance (`WorldDrawContext::draw_model_instances`, the model resolved with the other standalone models).
  `Affine` and `Chain` are a pose stack as a matrix and as the operations that made it: the matrix goes to the instance, the operations are
  replayed by a block entity's draw (`translate`, `scale`, `rotate_about`).
- **Placed**: each block entity of the three draws the overlay at its target track in its own pose (`TrackTargetingBehaviour.render`), with
  `Overlay` `SKIP` / `DUAL` for signals. The station raises its flag (`StationRenderer.renderFlag`: `flag_on`, `flag_off`, `flag_assemble`, the
  lift squared with the wiggle, the `LerpedFloat` that chases a tenth a tick) and, while it assembles with no train, draws a spot for each
  place a bogey may go (blue) or is (green). The station's block entity now says `TrainPresent` (synced when it changes); the client scans the
  assembly itself (`track_station::refresh`, every second). The spots are four boxes with the model's own UVs and texture, tinted, because a
  model can't be tinted all over; their texture is imported by naming `block/track_overlay/assembling` in `track.py`'s `MODELS`.
- **Curves**: every track block entity that is drawn tells `train_overlay.rs` its curves (`TRACKS_WITH_TURNS`); each client tick, while an edge point
  item is held or a relocation runs, the eye's ray is tried against each curve's segments (`pick_curves`, the same boxes and order as
  `pickCurves`, rotated into each segment's frame). The segment under the cursor is outlined (`drawCurveSelection`, black at `.4` alpha) and a right
  click on it, in either click hook, is cancelled on the client and sent as `create:curve_click` (what `CurvedTrackSelectionPacket` and the relocation
  packet carry: the block, the curve's key, the segment and the side). The server (`track_target.rs` `select_curve`; `train_relocate.rs`) answers in the
  sender's own turn. A selection on a curve is the component's `bezier` entry (`TRACK_TARGETING_ITEM_BEZIER`); `item_data` already wrote
  `Bezier` into a placed block and `ensure_point` places the point with `bezier_graph_location_at`.
- **Relocation**: a Wrench click on a carriage that no block of it took starts a session (`handleSpecialInteractions`: the one edit of `structure_click.rs`).
  While it runs the client sends the track under the cursor and the look (`create:relocation_hover`, when it changes and every 10 ticks); the
  server walks the wheels there (`relocator::preview`, the same walk as `relocate(simulate)` with the places recorded, up to the first stretch that
  fails) and answers (`create:relocation_preview`) with the places and whether the train fits. The client draws the line at `-.925` below the
  places, `0x95CD41` and the last stretch `0xEA5C2B` when it can't be, alternate pieces thinner; the server says "Can relocate to here, Click to
  Confirm" (green) or "Cannot relocate Train to here" (red) on the action bar. A curve is clicked the same way as for the edge points.
- **The Train Hat**: Horizon draws on a mob through entity layers (`register_entity_layers`, `EntityRenderLayer::submit`: the entity's frame, a
  humanoid's head pose in `PosedParts`). A layer has no host, so `train_hat.rs` has the server tell each player which entity ids wear the hat
  (`create:train_hats`, from `player_tick`: `trains::hat_wearers` over `seat::riders_with_ids`, `schedule_hand::wears_train_hat`). The pose is
  `CreateHatArmorLayer`'s chain; the head is the humanoid model's `head` part (zombies, skeletons, players) or, for villagers and illagers, the
  model's origin turned by the head's yaw and pitch.

Differences and what is left out:
- The graphs aren't on clients: the held overlay is checked against them only where the client can read the server's (single-player, a LAN
  host); elsewhere it shows on any track. The relocation preview is the server's, so it works everywhere.
- The overlay instance's light is the track block's with a floor of 4; the flag's `LerpedFloat` runs on the frame's clock; a tilted track's shift isn't
  drawn (glue part 6 has the girder and the outline).
- **The hat on a mob needs the mob's head**: Create reads it off the live model parts (`TrainHatInfo`); a layer sees only a humanoid's, so
  only the zombie family, skeletons, villagers, the trader, the illagers and players get one, with head cubes taken from the vanilla models (not read
  from Horizon's) and the villagers' renderer scale of `0.9375`. Mobs with a `train_hat_info` file (a pig, a witch, a piglin ...) go without. The
  helmet check (`getHatFor` returns nothing for a worn item) and `TrainHat` in a mob's data aren't read.
- **A carriage's Blaze Burner hat isn't drawn**: the burner's head isn't drawn in the structure at all (`BlazeBurnerRenderer.renderInContraption`),
  so a hat on it has nothing to sit on. `burner_wears_hat` and `hat_placement` in `schedule_hand.rs` are ready for it.
- To check in game: hold a Station, Signal and Observer over straight and curved track (overlay, side flips with the look, sneak-click clears, a
  second click places with the point on the curve), a placed signal in `DUAL` and `SKIP`, the flag rising with a train in and while assembling
  (and the spots, blue and green, where bogeys go), then a Wrench on a carriage: the line follows the cursor, green or orange, the message,
  a click on a straight piece and on a curve, sneak-click aborts; a villager on a conductor seat of a carriage with a schedule wearing the hat, the
  hat following its head, a player in that seat, and no hat on a plain seat; and no panic in `latest.log` (a hook that panics every frame costs seconds).

## Glue part 4c: more cargo, mail, lead seating, elevator doors, portals (not played)

- **Cargo**: a Depot (its slot 0), a Toolbox (`Inventory.Items`, 32 slots) and a Creative Crate (two slots; a burn leaves it whole and
  the fuel's bucket is voided) on a carriage are cargo and fuel (`train_cargo::cargo_slots` / `items_path` / `is_bottomless`;
  `portable_interface_storage::items_of_with` / `apply_items_with`, which keep a Depot's output slots). The Portable Storage Interface
  still sees only chests, barrels, shulker boxes and vaults. Other mods' inventories (`FallbackMountedStorageType`) have no copy.
- **Mail** (`machines/train_mail.rs`, `postbox.rs`): Create has it (`runMailTransfer`). Only a Postbox links to a station
  (`TrainStationFrogportTarget.canSupport`); a Frogport links to a chain. Right-click a Track Station with a Postbox in hand to pick it,
  then place the Postbox within 5 blocks: its `Target` is `{type: "create:train_station", relative_pos}`. The Postbox's tick registers it
  every 10 ticks (`lazyTick`), a Name Tag re-registers it (`filterChanged`). `TrainEvent::MailTransfer` now runs the transfer; the
  station's records and the offline buffers are saved in the station block entity as `Ports`; `port_packages` (Fetch Packages) is
  answered. Differences: no selection outline, particles are a command, no ComputerCraft events.
- **Seating by lead**: `seat::leashed_by` (`SeatBlock.getLeashed`: a mob on the player's lead within 10 blocks, using
  `entity_leash_holder`) seats the mob on a block seat. Wired for a carriage's seat in glue part 4d.
- **Elevator doors**: an Elevator Contact has a door control (`DoorControl`, saved as the constant's name); `/elevator doors <mode>` sets it for
  the contact last right-clicked. A cabin's sliding doors open when the cabin has arrived (or is slow and not held) by the control of the
  contact at the column's target floor (`train_doors::tick_elevator`, `should_open_in_elevator`).
- **Portals**: rules only. What the API allows: `entity_teleport_to_level` moves players, mobs, items and vehicles (with passengers) between
  levels and `entity_travel_to_dimension` / `entity_portal` are hooks; blocks of another level read through `host.level(dim)` when it is loaded.
  What it can't: read the portal link (`Portal.getPortalDestination`, the points of interest), build a portal, or keep an entity in two levels
  (a carriage here is an anchor block entity per dimension, which `carriage.rs` already models). So `portal_track.rs` rebuilds the destination
  from the portal blocks the glue lists, without creating a portal. **Not glued**, because it needs a redesign: one set of graphs and trains per
  dimension (`track.rs`, `trains.rs`) must become one shared set (Create has one manager), `HostTracks` must read blocks of another dimension, the
  track block needs `connectToPortal` on its tick, `BoundLocation` / `BoundDimension` in its block entity and the `bound_ends` in `getConnected`,
  anchors need to be kept in both dimensions, and the cutoff (`portal_cutoff.rs`) applied to what is drawn and to the carriage's collision.

## Glue part 4d: lead seating on a carriage seat, the Train Hat on burners and on mobs from `train_hat_info` (not played)

- **Lead seating** (`SeatInteractionBehaviour`'s caller, `AbstractContraptionEntity.handlePlayerInteraction`): `structure_click.rs`'s `sit` gets the
  clicking player's entity id from the compat layer's `server_players()` view (`player_view`: `PlayerRef::entity().id()`), refuses a player who
  rides something, and calls `seat::leashed_by` (`SeatBlock.getLeashed`); a mob on the lead sits instead through the new
  `seat::sit_led_on_structure` (same body as `sit_mob_on_structure`, but the click ejects a mob already on the seat, as `toDismount.stopRiding()`
  does; a player on the seat still refuses). Without a led mob the player sits as before.
- **The Blaze Burner's hat** (`BlazeBurnerRenderer.renderShared` / `renderInContraption`, `BlazeBurnerMovementBehaviour.shouldRenderHat`): the burner's
  head, hat and rods are now one function (`burner::draw_head`), used by the block entity and by `burner::draw_in_structure`, which every moving
  structure's draw (`contraption::draw_blocks`) and a carriage's (`train_draw::draw_structure`) calls, so burners on bearings, pistons and carriages have
  their heads (they had only the cage). A carriage's conducting burners wear the hat while the train has a schedule: `carriage_contraption::hat_burners`
  (pure) is worked out every 20 ticks in `trains::place_carriages` and written as `Hats` (local positions) into the anchor's data, which goes out
  whole when it changes. The hat is lifted `hat_placement` (0.75; in a structure the head is never the small one) and turned half a turn past
  the head. A static burner wears it when its data has `TrainHat` (Create's `BlazeBurnerBlockEntity.hat`, which only Ponder sets); the update tag carries it.
  Differences: the head faces the block's `facing` (Create turns it to the camera, or along the train's motion for a conductor), no goggles.
- **The hat on any mob with `train_hat_info`**: the 58 entries of `VanillaHatOffsetGenerator` are `rules::trains::train_hat_info::INFO` (Create writes them as
  JSON files, so there is no data file here), with `info_for` (`TrainHatInfoReloadListener.getHatInfoFor`, minus the snow golem's pumpkin entry
  `SNOW_GOLEM_PUMPKIN`, which needs entity data a layer lacks). A layer can't read the renderer's model parts as `CreateHatArmorLayer` does, so
  `train_hat::client_setup` (`FMLClientSetupEvent`) bakes each type's vanilla layer with `ClientHost::bake_layer("minecraft:cow#main")` (and
  `_baby#main`), turns it into a `ModelNode` tree and `resolve` finds the chain of parts to the head, the head's box and the offset; `mount_ops`
  is `CreateHatArmorLayer.render`'s transform chain. 26.3's models carry the renderer's scale and lift in their root (a cat's root is 0.8 scaled), so
  the chain starts at the root. A part path is looked for from the root, then below any part of that name (the bee's `body`, the wolf's
  `real_head`); equines use `head_parts`. Types with no such part (pufferfish and tropical fish: one model per variant) get no hat. Piglins take Horizon's
  head pose; other models turn their `head` part with the entity's head angles. Boxes are read off the faces (six to a box), so a grown box
  reads slightly bigger than Create's. Not read: `train_hat_info` files of resource packs and other mods (`bake_layer` is fine, but there's no way
  to list a pack's folder), the head slot, and a model replaced by a resource pack after start-up.
- **Fixed on the way**: `train_hat::hat_ops` turned a head pitch-first (x, y, z) where `rotationZYX` is `Rz * Ry * Rx`; a head both pitched and turned sat wrong.
  `rotation_ops` is the one place now.
- **Not changed**: the existing zombie, skeleton, villager and illager mounts still multiply a baby's `age_scale` (0.5); 26.3 has separate baby layers for
  zombies, villagers and others (`zombie_baby#main`), so that may shrink the hat twice. To check in game with a baby zombie conductor.
- **One-shot pose fields (`set_client_update_fields`)**: the new API has it (`ModBlockEntityView::set_client_update_fields`), and the compat layer's
  `ModBlockEntity` doesn't carry it yet, but exposing it would not make only the pose travel. The fields go *over* what `block_entity_update_tag`
  returns, in the packet a block change sends, and the hook that builds the tag can't tell a change from a chunk send, so the anchor's tag must still
  hold the whole structure; it's sent alone only when the hook returns nothing, and then a chunk send carries nothing either. What is missing is
  either a way for the tag hook to know it is building a change, or a sync call that sends fields only. A redesign that sends the structure by message when
  a player first sees the anchor (as the pose news already goes) and returns no tag could use it: not done, because it changes how every carriage appears.
  The pose news message (`POSE_CHANNEL`) keeps the per-tick path small meanwhile.

To check in game: sit a leashed villager on a carriage seat (and a second one on an occupied mob seat, and a player seat which should refuse);
a Blaze Burner in front of Train Controls with a schedule on the train (hat on, off when the schedule goes); a burner on a bearing (head shown);
a conductor cow, pig, wolf, horse, cat, bee, ghast (hat on the head, sized by the head); a baby of each.

## Glue part 6: tilt, girder, the straight outline, breaking a curve (not played)

Rules in `track_tilt.rs`, `track_render.rs` (`baked_girders`), `track_outline.rs`, `curve_interaction.rs` (and `bezier.rs`' `y_offset_at`,
`track_block.rs`' `TrackView::y_offset`, `graph_helper.rs`' smoothing read); glue in `machines/track.rs`, `track_item.rs`, `track_draw.rs`,
`train_overlay.rs` and the new `track_curve.rs`.

- **Tilt** (`TrackBlockEntityTilt`): `try_apply_smoothing` is ported whole (the block must be flat, one axis, no portal, exactly two curves that
  go opposite ways with one falling and one climbing away; the high curve's end is raised by the slope and gets the smoothing offset in 16ths,
  both axes lean, the angle is saved as the block entity's `Smoothing`, each curve's as `Smoothing: [{V}, {V}]`). `track.rs` applies it to both
  ends after a curve is placed (`apply_tilt`), keeps the handles of a curve that leaves a tilted block (`captureSmoothingHandles`) and lets go of
  the tilt a tick later when the block no longer has two curves (`undo_tilt`, `restoreToOriginalCurve`). The graph reads it: `yOffsetAt` for
  curve ends, `getYOffsetForAxisEnd` for the straight ends (`HostTracks::connected`), the smoothing of the far end in `bezier_graph_location_at`;
  a changed block's nodes are taken out and made again (`queue_retrack`). A tilted block refuses to start or end a curve (`track.turn_start`).
- **Girder**: `GirderAngles` gives each piece two beams and four caps; `track_draw.rs` draws a curve saved with `Girder` (the three
  `metal_girder/segment_*` models are imported by `track.py`). A curve is placed with one when a Metal Girder is in the off hand (2026-12-02:
  `track_item.rs`, `track_paver.rs`: the cost, the girders beside straight runs, `not_enough_pavement`; HANDOFF.md has what to check).
- **Straight track's selection box** (`TrackBlockOutline.walkShapes`): the shapes of `TrackVoxelShapes` and `AllShapes.TRACK_*` as boxes, their
  edges as `VoxelShape.forAllEdges` finds them, the transforms as `walkShapes` makes them; drawn as world lines under the cursor, coloured as
  `renderShape` does while holding track.
- **Breaking a curve** (`CurvedTrackInteraction`): the client's progress (`BreakProgress`, `clientTick`) and the destroy and Wrench packets
  (`CurvedTrackDestroyPacket`, `create:curve_destroy`; the crack stage as `create:curve_break`). `track_curve.rs` checks the sender as
  `BlockEntityConfigurationPacket.handle` and `applySettings` do, cuts the curve at both ends, gives the Wrench's items to the player or drops
  them along the curve, plays the sounds.

Differences and what is left out:
- **The track's model is not tilted**: `TrackModel` turns a chunk model's quads, which a mod can't do. `tilt_point` is the ported transform, unused.
  A tilted block's graph and curves are right, the block itself draws flat. The overlay shift of a tilted track (`TrackBlock.prepareTrackOverlay`) is not there.
- The vanilla selection outline can't be cancelled, so the straight outline draws over it; the vanilla attack on the block behind a picked
  curve isn't cancelled (`onClickInput`), and a track item clicked on a curve is cancelled without Create's message.
- Break progress: no hit sound, particle or swing on the client, creative speed isn't known to the client (survival rate; the server still gives
  creative no drops), the destroy particles are left out, `RULE_DOBLOCKDROPS` is not read.
- The `Smoothing` entry's key `V` (`NBTHelper.intToCompound`) is from memory of catnip, which isn't in the source tree.
- Portal tracks (`boundLocation`) never smooth; the light of each girder piece isn't kept.
- To check in game: a curve out of a flat block into a climbing curve on one side and a falling one on the other (the block's `Smoothing` in
  `data get block`, a train crossing it, no graph errors), breaking one of the two curves (the tilt is undone a tick later), a Wrench sneak-click
  on a curve (items in the inventory, sound), holding attack on a curve (crack grows, the curve breaks with the drops along it), the outline of
  straight, diagonal, sloped, crossing and portal track, white or red while holding track, and no panic in `latest.log`.

## Glue part 6b: screens, map markers and the train display (not played)

Rules in `station_screen.rs` and `station_marker.rs`; glue in `mod/src/machines/station_screen.rs` (the client's screens) and
`track_station.rs` / `trains.rs` (the server's half).

- **`StationScreen`, `AssemblyScreen`, `AbstractStationScreen`, `StationEditPacket`, `TrainEditPacket`, `TrainIconType`**: right-clicking
  a Train Station opens a mod screen (`create:station_open`, then `create:station_view` every 5 ticks while it changes; the client says
  `create:station_edit`). `station_screen.rs` holds `tickTrainDisplay` (the train sliding in and out over 80 ticks), `updateAssemblyTooltip`,
  the text fields (a click selects all, Enter sends the name), the door control, the icon strip and widths, the assembly window's texts
  and wrapping, and the wire messages. The server applies edits through the existing `plan_edit` (`apply_edit`, quiet when the name or
  door did not change), a train edit only for the train at the open station within 20 blocks. `enterAssemblyMode` now disassembles a
  present train first, as Java does (the Disassemble button is the assembly button). The last assembly failure and carriage index are kept
  per station for the assembly window. The screen opens as the assembly screen when the station is assembling.
- **Not as in Create**: the windows use Create's own textures (imported from the jar at staging, flat rectangles only where the sheets are missing), the 3D station and flag in the corner are not
  drawn, the Color on Maps scroll never shows (`mapModsPresent`: no such mods on Horizon), and `AssemblyScreen`'s icon scroll is dead code in
  6.0.10 (`displayedTrain` is never assigned), so it is ported as `icon_step` only; `/train icon <traditional|electric|modern>` sets the
  icon. Computer behaviour is not ported. `/station` and its commands still work.
- **Train display**: "Players Seated" in the Train Status source now counts the players on the carriages' seats
  (`trains::count_passengers`). Create's `submitPredictions` reads no passengers, so the departure board is unchanged.
- **Station markers** (`StationMarker`, `StationMapData`, `MapItemSavedDataMixin`, `getPositionForMapMarker`): the rules are ported and tested
  (`StationMarkers`: add with the 63 pixel window and half-pixel rounding, toggle, the 256 tracked limit, `checkStations`, save and load).
  **Not glued**, because Horizon cannot show them as Create does: `map_decorations` is a client hook with no text (the name under the
  icon), nothing is saved in the map's data, the station icon (`textures/map/decorations/station.png`) is Create's art that would have to be
  imported as an atlas sprite, and the mod forwards no `map_decorations` hook yet. What glue would still need: the filled-map click in
  `right_click_block` (`StationBlock.useItemOn`), a per-map store (an attachment keyed by map id) feeding `StationMarkers`, and a client
  `map_decorations` that turns `decorations()` into `MapDecoration`s.

## Play-test fixes (2026-11-26)

A play-test on an old build (about `83aaba9`) could not assemble a train. Found by reading the code against Create's source;
none of it built or played (the task forbade it).

- **The graph learned new track only through the item.** `machines/track.rs` queued a block as added from `place_block` and the curve
  flow, and its sweep only looked for blocks that had *vanished*; nothing looked for new ones, so `/fill`, `/setblock`, structures,
  pistons and a block put back after a replacement never reached the graph (Create: `TrackBlock.onPlace` schedules a tick, `tick`
  runs `onRailAdded`). Now every track block entity ticks (`block_entity_ticks`) and `note_present` queues any block the graph
  doesn't have; the queue budget is 256 a tick and the queue has a set beside it, so a long `/fill` isn't quadratic. The sweep also
  compares each known block's ends with what it had when added (`rules/trains/discovery.rs` `registration`) and re-tracks a block
  replaced in place (a different shape by `setblock`). The Train Station item's first click calls `register_now`, so a click made a
  tick after a `fill` works.
- **The graph could be wiped every second.** `sync` (every 20 ticks) reset the whole dimension (graphs, known ends, trains) whenever
  the level attachment read back without a token. `discovery::sync` keeps the graphs of the same world and only rewrites the token.
  Together with the above this would explain "bound only after minutes" and a station stuck at `TargetTrack [0,0,0]`.
- **Removal and adding are symmetric.** The removal path was already `onRailRemoved` with the ends the block had; the missing half
  was re-adding (above). Test: `propagator::a_block_replaced_and_put_back_rejoins_the_graph`.
- **Bogeys sit above the track, not on it.** In Create the bogey does not replace the track block: `StationBlockEntity.trackClicked`
  puts it at `pos + up` (`getUpNormal`) of a track piece inside the station's assembly area, and the graph keeps the track block. A bogey
  placed where track was removes that track. Only offset 0 (the track block next to the station's own) is valid for the first bogey,
  then at least 3 from the others (`isValidBogeyOffset`). The `/station` text now says so.
- **Train Casing on the track** is `track_station.rs` `track_clicked` (a port of `trackClicked`, via `TrackBlock.useItemOn`); it needs the
  station in assembly mode with a bound track (the scan fills the assembly area) and a click inside the area. It was not broken by itself:
  an unbound station or a graph without the track had no assembly area, so the click fell through. Not verified in game.
- **The selection leaked.** Placing a block item copies the stack's components into the block entity: `create:track_connecting_from` into
  a track, `create:track_targeting_item_selection` into a station, signal or observer. All four block entities now drop the
  keys (`track::strip_components`) when placed and on their first tick, and `track_target::place_block` clears the selection
  whether or not it could read it; the track item forgets a selection a plain placement saw (`track_item::forget`), so the next inventory
  tick takes it off the stack and the next click on a track is a first point.
- **Load warnings.** `bogey.py` and `factory_gauge.py` now list the standalone models the Rust asks for (`MODELS`): the seven bogey
  models (`bogey_frame`, `bogey_wheel`, the five `bogey_drive*`) and the eight `factory_gauge/connections/{arrow,line}_{north,east,south,west}`.
  The importer copies only listed models (checked with a staging run against the 6.0.10 jar).
- **`/station` chat replies.** `train_net::tell` now falls back to the action bar when the chat line is refused. A dropped reply was not
  reproduced; other ways it can vanish are `compat/world.rs` `run_mod_command` returning `Continue` when the usage doesn't match or no
  acting player is found.

Re-check in game: `/fill` a strip of `create:track`, right-click the Train Station item on it at once (the first click should select);
place the station: its `TargetTrack` is not `[0,0,0]`, and the placed track and station have no `create:track_*` in their `components`
(`/data get block`); `/station assembly`, Train Casing on the first track block past the station, then a second three or more blocks
along; `setblock` over a track block with another shape and with air and back, then `/station assemble`; the load log has no
`standalone model ... not loaded` lines.

## Glue part 7: train sounds (not heard in game)

Branch `worktree-agent-a6693d0b09fd85aea`; type-checked and unit-tested only. Rules `rules/trains/sounds.rs`, glue `machines/train_sounds.rs`
(Create: `CarriageSounds`, `ArrivalSoundQueue`, `HonkPacket`, `TrainHUD.tick`'s honk key, `Train.determineHonk`).
- **Rolling loops (client):** every carriage anchor ticks on the client (`parts.rs` `block_entity_client_tick`), reads the pose it is drawn
  from and runs `CarriageSounds.tick`: speed, distance and approach factors (`LerpedFloat.chase` with `Chaser.exp`, the same numbers), one
  carriage per train owns the three loops `train` (rumble, pitch from speed), `train2` (wheels) and `train3` (muffled, for a camera riding
  the carriage; crossfaded in over ~20 ticks) and the others lend it their volume when they are louder. The leading carriage also puffs
  `steam`, and a train that stops lets a hiss go (lava extinguish, trapdoor, steam).
- **Honk:** while driving (`/train drive` or Train Controls), hold **left control** (the default sprint key): a `whistle_train_manual`
  (`_low` for a large whistle) loop plays, fading in and out, with an end sound 1 and 0.5 loud. It needs a steam whistle on the train: the
  pitch and size come from the first whistle in the train (`determineHonk`: in the order the arrival walk would reach it, the last
  carriage with a whistle decides). Other players near the train hear it.
- **Arrival:** a train that has announced its arrival (a destination more than 100 blocks away, then within 60) walks the bells, note
  blocks and steam whistles of its carriages two ticks a step, front to back, each sounding at its carriage (`whistle_train`,
  `whistle_train_low`, vanilla bell, note block instrument, Haunted Bell).
- **What to listen for:** a train under about 4 blocks per second has no wheels (Create's own threshold: `train2` is silent until
  the speed factor passes 0.21); above it the wheels rise with speed, `train` rumbles higher and louder, and the sounds fade out
  by ~65 blocks. Sit in a carriage (a seat): the wheels swap to the muffled `train3`. Stand close as it passes: the loops follow
  it in steps, not smoothly (see below). The front carriage chuffs steam in a 4-tick pattern while moving and hisses once it stops.
  Honk with left control: a rising horn, two echoes at the end; no whistle means no sound. Start a schedule or route from far away:
  a whistle (and bells) as it nears the station.
- **Approximations:** a loop can't change pitch or place, so it is faded every tick and started again when its pitch moves 0.1 or its
  place drifts 12 blocks (4 for the honk), and the rolling loops use no attenuation of their own (the distance is already in their
  volume): the direction you hear is where the loop started. The camera counts as riding when it has any vehicle within half the
  bogey spacing plus 6 blocks. The bogey anchors come from the pose and the spacing. Stalled carriages aren't known to the client.
  The honk key can't be rebound. The arrival queue's carriage offsets are cumulative carriage spacings. No `GameEvent.RESONATE_15`
  or advancement. Create plays the arrival sounds on the neutral group with only the main event, and so do we (not `create_sound`).
- Also moved onto `util::create_sound`: the curve's wrench-remove, the Track and Target item denials and clicks, the schedule hand's
  confirm and deny, and the steam whistle's `whistle*` samples.

## Next

1. Play-test glue parts 3, 4, 4b, 4c, 4d, 5, 6 and 6b (HANDOFF.md lists what to watch; for 6b: right-click a station, rename, assemble and
   disassemble through the buttons, the door control, the train name).
2. Gluing portals (see glue part 4c) and the station map markers (see glue part 6b).
3. (Glue part 6 did the girder and tilt of a curve, the straight outline and the break and Wrench pick-up of a curve.) What is left of them:
   tilting the track's model, the overlay shift of a tilted track, the client's hit sound and particles. (A curve with a girder is placed since 2026-12-02;
   other pavement blocks are not.)
4. Hats: the snow golem's pumpkin entry, `train_hat_info` files of resource packs, the burner's goggles and its head turning to the camera or along
   the train, the baby scale of the older mounts (see glue part 4d).
5. One-shot update fields for the pose: needs a tag hook that knows it builds a change, or a fields-only sync (see glue part 4d).


## Schedule editor and Display Link screens (2026-12-02; type-checked and unit-tested only, not played)

`ScheduleScreen` is `machines/schedule_screen.rs` (logic: `rules/trains/schedule_screen.rs`), `DisplayLinkScreen` is `machines/display_link_screen.rs`
(logic: `rules/display_link_screen.rs`). Both are mod screens like the station's: the server opens them with a custom message, the screen edits its own copy
and sends the result when it closes. `/schedule` and the Display Link's Wrench and name tag clicks still work.

What to check in game:
- **Schedule editor.** Right-click a Schedule: the window (`schedule.png`) lists the stops as cards. Check: `+` at the end adds a stop through the editor
  (type scroll over the card, Enter in a text box or the tick confirms; Escape leaves the editor first); a click on a stop's summary edits it; the
  x, duplicate, up and down buttons on the card's right; the `+` under a condition adds one, the one after the last column an alternative, a right click removes
  a condition (not the last); the shift wheel scrolls a card's columns sideways; the loop, reset and skip buttons and the pointer by the current stop; close
  the screen and the Schedule in hand has the change (tooltip, `/schedule`). Scroll fields change on the wheel and on a click (right click down).
- **Ghost slots** (item and fluid cargo filters, redstone link frequencies): the area under the editor shows a grid of the player's distinct items (the
  inventory's place in Create's screen), click the slot then an item, right click the slot to clear. A fluid filter offers buckets and bottles.
- **Display Link.** Empty-handed right click on a link with a target: the window (`display_link.png`) with the source block and type (scroll or click when there
  are several), the target and its line (scroll or click when there are several rows), the label or station filter box and the source's option. Close it and the
  link writes the target again with the new settings. A link with no target yet still cycles the source and says "has no valid target".
- **Textures.** The sheets `schedule`, `display_link` and `player_inventory` (and `schedule_2`'s editor part) must be found in the GUI atlas as the
  station's are; flat rectangles show where they are not. Check the cards' strips against Create's, and that the list does not draw outside its window
  (text and items hide when not wholly inside the list's clip; there is no scissor).

Known differences: no stop suggestions (`DestinationSuggestions`) and no per-instruction icons; instruction and condition names, and the editor's titles, are
written here in English (Create's lang file is not read), some may not match its wording; the list's top and bottom fades are a few flat bands; the pressed
look of a button, the indicator under the loop button and the 3D link in the Display Link window's corner are not drawn; the Display Link icons do not open
Ponder; the station summary's two column inputs are one list of layouts; the server does not check the player's distance to the link for a screen edit.
