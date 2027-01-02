# Kinetics

## The kinetics core

| Block | Behaviour |
|---|---|
| Shaft | Passes rotation along its axis |
| Cogwheel | Shaft along its axis; reverses a small cogwheel beside it |
| Large Cogwheel | Drives a diagonal small cogwheel at twice the speed, reversed; meshes with a large one on another axis at a corner |
| Gearbox | Four shafts: the one opposite the input is reversed, the side ones turn |
| Creative Motor | Makes 16 RPM by default, with 16,384 su of capacity per RPM |
| Hand Crank | Generates rotation when turned by hand |
| Water Wheel | Generates rotation from nearby flowing water; planks clicked on it, or on the Large Water Wheel, change its wood (vanilla's woods) |

Also: Andesite Alloy, recipes, loot tables and a creative tab. Right-click with the Wrench to turn a kinetic block
to its next axis. A Creative Motor's speed is its value box (hold the right button on it, see [Settings](Settings.md)).
Sneak-right-click to pick up any block of Create's, and Observers, Hoppers, rails, redstone and the like, in Survival too.

Network rules follow Create's `RotationPropagator`: the fastest generator sets a network's speed, a block asked for
two speeds at once or for more than 256 RPM breaks, and a network with more stress than capacity stops. Nothing in
this slice costs stress yet; the accounting is there for the machines that will.

## Machines

How far each module has been tried in game is on [Status](Status.md).

| Module | What it adds |
|---|---|
| Transmission | Andesite and Brass Encased Shafts and Cogwheels (casing on a shaft, wrench to toggle ends), Clutch, Gearshift, Encased Chain Drive, Adjustable Chain Gearshift, Speedometer, Stressometer |
| Millstone | Mills items with Create's 47 milling recipes; hoppers in and out, right-click to collect |
| Crushing Wheels | Two wheels make a controller that crushes items (55 crushing recipes, milling as fallback) and pulls mobs and players through, hurting them |
| Encased Fan, Nozzle | Air current that pushes and pulls items, mobs and players; washing and haunting (34 recipes) with Create's catalysts; smoking and blasting from vanilla's recipes, data packs included (lava burns every item that nothing smelts and that is not fire resistant, as Create's does). Works on items on the ground, on depots and on belts in the air or one block below it. Damage and effects on entities; a horse in soul fire's air becomes a skeleton horse |
| Basin, Mechanical Mixer | Basin with item slots, fluid tanks, a recipe filter and spout output; mixer with Create's mixing recipes and heat requirements |
| Blaze Burner | Fuel, Blaze Cakes, heat levels, capturing a Blaze, the lit burner |
| Mechanical Drill | Breaks the block in front at Create's speed for its hardness, with the crack shown; hurts entities |
| Mechanical Saw | Sideways: breaks blocks and fells whole trees (Create's `TreeCutter`). Upright: cuts items dropped on it or carried in by belts with `create:cutting` and stonecutting recipes, opens packages, and hands results on to a belt, a depot or a belt funnel on top |
| Steam | The boiler on a Fluid Tank, heated by Blaze Burners and fed water by pipes, with its gauge; the Steam Engine turning a Powered Shaft; the Steam Whistle and its extensions, pitched by size |
| Small kinetics | Weighted Ejector (throws items and entities along Create's arc to a target picked with the item), Turntable, Cuckoo Clock and Mysterious Cuckoo Clock, Large Water Wheel, Wooden and Metal Brackets on shafts, cogwheels and pipes |
| Deployer | Uses its held item on the block or entity two in front (USE: sets filters and Redstone Link frequencies, dyes Toolboxes and Nixie Tubes, fuels Blaze Burners, places blocks, plants, tills, fills and empties buckets, lights fires, shears; not boats; food, drinks and potions are fed to the player there), or attacks and mines (PUNCH, toggled with the Wrench) with its item's strength, speed and enchantments, keeping the drops; over a belt or depot it applies Create's 167 deploying and 7 item-application recipes, polishes with Sand Paper in its hand, and does the deploying steps of a sequenced assembly; the hand and pole are drawn moving |
| Sand Paper, Red Sand Paper | Hold the right mouse button for 32 ticks with Rose Quartz in the other hand, or lying on the floor where you look: it becomes Polished Rose Quartz (`create:sandpaper_polishing`) and the paper wears by one of 8. The Deployer does the same on belts and depots. Polished Rose Quartz is what the Electron Tube and the Rose Quartz Lamp need, which opens the brass tier's crafting |
| Sequenced assembly | An item in the middle of an assembly is its transitional item (Incomplete Precision Mechanism, Unprocessed Obsidian Sheet) with a progress bar and a tooltip that lists the next steps. The Deployer, Mechanical Press, Mechanical Saw and Spout each do the step of their kind on belts and depots (and the press and saw on the ground and the saw blade), in the recipe's order, looping as many times as it says; the last step's item is one of the recipe's results by weight. In: the Precision Mechanism (gold sheet, cogwheel, large cogwheel and iron nugget, five times, which the Mechanical Arm needs) and the Sturdy Sheet (obsidian dust, lava from a Spout, two presses). |
| Mechanical Crafter | Wrench-join crafters into a grid (click the edge of a face), turn the pointing with the Wrench on the front, items in by hand, funnel, chute, Mechanical Arm, Deployer or hopper (one item to each crafter in reading order), a Crafter Slot Cover to leave a hole. A full grid, or a redstone pulse, passes the items along the arrows to the last crafter, which crafts (crafting-table recipes and Create's `create:mechanical_crafting`) and hands the result to the belt, depot, chest or basin it points at, or throws everything out. The items and the result are drawn moving along. Crafting-table recipes are the game's own, data packs included. Played |
| Flywheel | A brass wheel on a shaft axis, drawn on the shaft it sits on. It turns with the network and keeps turning after the power goes (each tick it closes 1/64 of the gap to the shaft's speed, as Create's does); no stress of its own. Recipe: 8 brass ingots round a shaft |
| Sequenced Gearshift | A casing with a shaft out of each end that runs a list of up to five instructions (turn by an angle, turn to move a piston, pulley or gantry, delay, await a redstone pulse, end), each at the input's speed forward or back, normal or double, when redstone starts it; the input end is the one the rotation comes in by, the output turns by the instruction's modifier and stands still in a delay, a wait and when idle. The comparator reads the instruction running. Edited with clicks ([Settings](Settings.md)) |
| Rotation Speed Controller | A shaft through a casing that, under a large cogwheel across it, drives that cogwheel (and whatever it meshes with) at its target speed, -256 to 256 RPM, as long as its own shaft turns, at any speed. The output costs stress out of the input's generators, as one network ([Settings](Settings.md)) |
| Contraption Controls | A panel with a button and a dial, facing the player: a click turns it off and on (the button sinks, the dial turns half way round), redstone power turns it off, and its filter slot takes an item from `create:contraption_controlled`. On a moving structure it switches the actors its filter names, and in an elevator's cabin it picks the floor ([Contraptions](Contraptions.md)) |

Sand Paper and sequenced assembly's known differences from Create (`native/api/src/machines/sand_paper.rs`,
`sequenced.rs`; the rules are `native/kinetics/src/rules/sandpaper.rs` and `sequenced.rs`): Create takes the item to
polish into the paper when the use starts (`SAND_PAPER_POLISHING`) and gives it back if the use is let go; Horizon
can't change the held stack from a use hook, so nothing is taken until the 32 ticks are over, when the item is looked
for again (the other hand, or on the floor where you look) and polished if it is still there, so letting go early
costs nothing and the paper doesn't show what it polishes. The use starts only with something to polish, but a client
shows the eating pose for the click until the server's answer. The paper's sound is played on
Create's schedule from the use tick. It scrapes weathered copper and takes wax off. An item's assembly progress is a Horizon component (`create:sequenced_assembly`: recipe id, step, progress),
which clients get for the bar and the tooltip. Only deploying, pressing, cutting and filling steps run (all of Create's have one
of these).

Flywheel, Sequenced Gearshift, Rotation Speed Controller and Contraption Controls' known differences from Create
(`native/api/src/machines/flywheel.rs`, `sequenced_gearshift.rs`, `speed_controller.rs`, `contraption_controls.rs`; the
rules are `native/kinetics/src/rules/` of the same names, and `Joint::Sequenced` and `Joint::SpeedController` in the
solver): none has a stress impact (`CStress.setNoImpact`), so the goggles' table needed nothing. All four were
played on 2026-12-26 (the Sequenced Gearshift: a 90 degree turn on a pulse).

- **Flywheel**: the wheel's chase and turn are worked out from the game time and where it stood when the speed last
  changed, so a client that arrives sees it where it really is (Create's client starts from standing still).
- **Sequenced Gearshift**: a turning instruction's target goes down the network (Create's `SequenceContext`), so a Mechanical
  Bearing stops at exactly the angle, and a piston, pulley or gantry at exactly the distance, geared up or down as the
  network is; a Valve Handle's turn does the same. If the speed changes in the middle, what is left to turn stays as it is
  (Create hands the machine the whole target again). Create counts an interrupted instruction's progress at the input's
  speed whatever the modifier; here it is at the output's. The input is the end the network reaches first (a generator's
  side); an idle or waiting gearshift passes nothing on the other end. Redstone is read each tick but acts only when the
  signal changes. The Wrench doesn't turn it (see [Settings](Settings.md)): sneak-place it, or place it again, for another
  axis. No `TransformableBlock` (it isn't rotated by a moving structure) and no ComputerCraft peripheral.
- **Rotation Speed Controller**: the output only goes from the controller to the cogwheel (Create's `getConveyedSpeed`
  also lets a driven cogwheel power the controller's shaft); the cogwheel is one more generator in its network, so a
  faster motor on the output side wins and two against each other jam. The output side's stress comes out of the
  input's capacity and, if it is more, stops both sides. The bracket and the axis under a cogwheel are fixed from the
  server's tick and the placement hook.
- **Contraption Controls**: no `open` or `virtual` states.
