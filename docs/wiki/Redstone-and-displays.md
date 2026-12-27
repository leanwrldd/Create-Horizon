# Redstone and displays

How far each module has been tried in game is on [Status](Status.md).

| Module | What it adds |
|---|---|
| Redstone parts | Redstone Link (frequency set by clicking each half with an item), Analog Lever, Pulse Repeater, Pulse Extender and Pulse Timer (the Wrench on a side steps the delay), Powered Latch and Toggle Latch, Rose Quartz Lamp |
| Display Link, Display Board, Nixie Tubes | Display Link: reads the block it sits on and writes text to a sign, a lectern, a row of Nixie Tubes or a Display Board up to 64 blocks away; click the target with the link in hand, then place it. Sources: Speedometer (RPM), Stressometer (bar, percent, su, capacity, remaining), Cuckoo Clock (time of day, stopwatch), Smart Observer (item count, item list, fluid amount, fluid list), Threshold Switch (fill level), belts, depots and weighted ejectors (item names), Seats (rider's name), a vanilla Target block (redstone power), Nixie Tubes, Elevator Contacts (the floor the cabin passed last), Fluid Tanks (the boiler's level, size, water and heat), Andesite and Brass Tunnels (items passed in total, or per second, minute or hour), a Smart Observer's first package (its address), Enchanting Tables (the best level offered), Respawn Anchors (player deaths), Command Blocks (a scoreboard objective), Factory Gauges, Stations and Train Observers. Type of information, display option, label and start line are set on Create's screen (below). Display Board: a flap display on a 30 RPM cogwheel that joins into boards up to 32 wide and tall, shows lines of text on flaps that spin before they settle, and takes a name tag (a line), a dye (its colour), a glow ink sac and an empty hand (clears a line). Nixie Tubes: sixteen colours, two glowing digits showing redstone strength, or text from a name tag or a link along a row of tubes; a dye recolours the whole row |

An empty hand on a Display Link opens Create's screen (the type of information, the line it starts at, the source's option and label). Clicks do some of it too (`display_link.rs`): the Wrench on the face the link looks out of steps the line it starts writing at, on any other face the source's option (display mode, time format, number format); a name tag sets the label; the Wrench sneaking picks it up. The Display Link, Display Board and Nixie Tubes have not been played: type-checked and unit-tested only. Known differences from Create: the deaths and the scoreboard list only the players who are online; text is plain (a boiler's bars keep their colours) and the flaps' colours are one per line; a Display Link reading a redstone or nixie source and a Display Board's joins are polled (a few ticks, up to half a second for joins) rather than driven by block updates; the lines a link wrote first on a sign or lectern are remembered in memory, not saved; a Nixie Tube has a cube hit box; a Display Board placed against another takes its facing only when that board was clicked; the flap spin and its sounds are worked out from the game time the text changed (the same on every client) and are not Create's per-client random.

## Comparators

| Machine | What a comparator beside it reads |
|---|---|
| Fluid Tank, Spout, Item Drain | How full it is; any block of a Fluid Tank gives the whole tank's level |
| Depot, Weighted Ejector | How much lies on it against one stack (the Ejector: against its stack size setting) |
| Basin | Its nine input slots |
| Backtank | Its air |
| Blaze Burner | 0 smouldering, 1 fading, 2 kindled, 3 seething; a burner lit with a plain flame 1, with a soul flame 2 |
| Speedometer, Stressometer | How far the dial has turned |
| Packager, Repackager | 15 while a package is held or moving |
| Frogport, Postbox | How many of the 18 slots hold a package |
| Item Vault, Toolbox | How full it is |
| Portable Interfaces, Redstone Requester, Sequenced Gearshift, Lectern Controller, Controller Rail, Train Signal and Station | As in Create, from their state |
