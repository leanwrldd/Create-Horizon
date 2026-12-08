# Status

## Progress

The progress chart and the table of blocks and items ported per area are on the [README](https://github.com/leanwrldd/Create-Horizon/blob/main/README.md#progress), where `python tools/progress.py` redraws them.

## In-game tests of the machine modules

Every machine module on the area pages was written from Create's source and passes the unit tests, the type-check against Horizon,
the content build and the native build. An in-game test on 2026-11-15 (MCP-driven, `create-dev`) found the
content mod loading with no errors and every module doing its main job: encasing, clutch and gearshift
on redstone, chain drives and the adjustable gearshift's ratio, the gauges, milling, crushing, fan pushing,
pulling and washing, basin and mixer (unheated and heated brass), burner fuel and Blaze Cakes, ore drops and
the building blocks. Not tested yet: mobs in crushing wheels, the fan on players, the nozzle's air, the
stressometer under load, food, zinc generation. A second test the same day found wave 2 working: tanks and
their windows, pipes and the pump, the drill, both saws, the press over a basin, belt and depot, belt hand-off
and hoppers on a depot, and the Blaze Burner's head in every lit state. Fixed after it, not yet re-tested: a
bucket on a tank also poured water beside it or filled twice, and the saw had no log recipes. Not tested yet:
chutes, funnels and steam (wave 3). Each module's own file
(`native/api/src/machines/<name>.rs`, `tools/content/<name>.py`) lists its known differences from Create at
the top. [MODULES.md](https://github.com/leanwrldd/Create-Horizon/blob/main/MODULES.md) explains the layout.

## Broad gaps across the machine modules

The gaps that belong to one area are on its page.

- Vanilla's recipes are read through the new mod API (`LevelRef::recipe_for`, `Host::recipes_of_type`), data
  packs included: the Mechanical Crafter's crafting (grids up to 3x3), the Encased Fan's smoking and blasting,
  the Attribute Filter's smeltable, smokable and blastable, the saw's stonecutting, the Crafting Blueprint, the
  mixer's shapeless crafting and the press's compressing of four or nine identical ingredients. Only the items
  immune to fire are still a baked tag, `create:fan_fire_resistant` (`tools/content/_fan_cooking_gen.py`).
- Redstone and neighbour changes are polled each tick rather than heard.
- The wood cutting and concrete washing recipes Create writes at load time (`RuntimeDataGenerator`) are baked
  for vanilla's items.

## Not done, and known differences from Create

- Open pipe ends, the Clockwork Bearing, trains and the rest of
  logistics. Schematics are in, with the differences listed in their section (the Schematicannon's
  Material List, entities and belts are missing).
- The Deployer, the storage blocks, the Mechanical Arm, the Mechanical Crafter, tunnels, the Display Link,
  Display Board and Nixie Tubes, girders, seats and copycats have not been tried in
  game. The Spout, Item Drain, valves, smart pipes, redstone parts and small kinetic blocks were (build
  `8d883ba`); the double-acting empty-hand clicks and the Rose Quartz Lamp comparator reading found there
  are fixed since but not re-tested. Their
  filters and settings use value boxes (see [Settings](Settings.md); not tried in game) or click stand-ins where one isn't ported, and redstone is polled
  every tick rather than heard.
- A network only includes loaded, ticking blocks: the part of a line in an unloaded chunk drops out.
- A speed change takes one tick to reach each block, and is not eased.
- The vertical gearbox item and waterlogging are missing.

All seven kinetic blocks rendered in `create-dev` on the native build. The Creative Motor, Hand Crank and
Water Wheel each drove a connected shaft in the in-game MCP test. See [HANDOFF.md](https://github.com/leanwrldd/Create-Horizon/blob/main/HANDOFF.md) for the results.
