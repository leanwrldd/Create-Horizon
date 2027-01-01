# Logistics

## Depot

Right-click the top of a Depot with an item to put the whole stack on it; right-click the top again, with anything
or nothing in hand, to take the stack back (`SharedDepotBlockMethods.onUse`). The item slides in from the side the
player faces and settles in the centre, as Create's does. The stack is saved in the block entity's one item slot and
drops when the block is broken; the sneak-wrench picks the Depot up. Its logic is in `native/api/src/depot.rs`.

Belts ending at it hand their items on, items landing on it are caught, hoppers feed and empty it, and a press
above presses what it holds, putting extra results in eight output slots drawn in a ring (Belts II, below).

Not yet: funnels, upright and package items. A block item's model is told apart from a flat
one by whether the item names a block, not by its model's `gui3d` flag.

## Mechanical Belt

Click a shaft with the Mechanical Belt (`create:belt_connector`, six dried kelp), then a second shaft on the same
axis, closer than 20 blocks (`BeltConnectorItem.canConnect`): level and across the shafts' axis for a flat belt, one
block up for each block along for a sloped one, straight above for a vertical one, and two upright shafts for a
sideways one; sneak-click to forget the first. The belt turns with the shafts at its ends and at any shaft it was laid through. It moves at
RPM / 480 blocks a tick (`BeltBlockEntity.getBeltMovementSpeed`).

Drop items on it and each stack (up to its maximum size) rides as one, keeping a block from the one ahead
(`BeltInventory.tick`). At the end, an open block lets it fly off as an item entity (`eject`); a block whose face
towards the belt is full holds it 0.45 blocks short, and the stacks behind queue up (`Ending.BLOCKED`). An empty hand
takes the stacks off the block clicked. Breaking a block takes the whole belt down at once: it drops one Belt Connector and
everything the belt carried, and leaves shafts at the pulleys. Rules and tests are in
`native/kinetics/src/belt.rs`, the hooks in `native/api/src/belt.rs`.

A belt ending at another belt, a depot, a basin or an upright saw hands its items on (`Ending.INSERT`), a press
over a belt stops each item and presses it one at a time, and casings and dye can be put on (Belts II, below).

The belt's texture scrolls with its speed and shows its dye, and an andesite casing draws as andesite (all through
Horizon's UV shift, `Host::draw_terrain_model`, API 564; not yet checked in game).

Belts III: sloped, vertical and sideways belts. Items ride a slope as they ride a flat belt (tilted on it, up or
down a block for each block along, handing on and flying off at the ends along the slope); processors, funnels and
tunnels still work on flat belts only, as in Create. A vertical or a sideways belt only turns (it carries nothing, as
`BeltBlock.canTransportObjects` says), and casings go on every slope. Players and mobs standing on a turning belt
are carried along it and up and down slopes (below); sneaking or flying players stay put. The belt's outline and
collision follow Create's `BeltShapes`, a staircase on a slope, so a person walks up one.

Entities are pushed, not moved: Horizon gives a server mod velocity (`entity_push` for a mob, a message that makes a
player's client push them, as the Fan does) and no `Entity.move`, so an entity eases up to the belt's speed over a
few ticks. Not carried: the pull towards the belt's line, Slowness on mobs, and the cardboard and diving boots
exceptions.

A belt that lies already can be changed (`BeltSlicer`). The Wrench on the outer half of an end takes that block off;
further in it cuts the belt in two, for the shafts the new ends need and a Belt Connector from the inventory. A Belt
Connector on the outer half of an end adds a block, or joins the belt that is there and gives two shafts and a connector
back. A Shaft on a middle block goes through it, and the Wrench on the side of such a block takes it out again.

Not yet: upright items. The first shaft is remembered per player rather than on the item; until you click the second one,
specks run to where you look, green where a belt can go and red where it can't.

## Machines

How far each module has been tried in game is on [Status](Status.md). Filter items are under [Small leftovers](Curiosities.md#small-leftovers).

| Module | What it adds |
|---|---|
| Belts II | Compacting with the press over a basin; the press over a belt and a depot; belt hand-off; depot output slots and hoppers; belt casings and dye |
| Belts III | Sloped, vertical and sideways belts with their models, scroll, shapes and casings; items riding slopes; players, mobs and minecarts carried by a turning belt (pushed, not moved) |
| Chutes, Funnels | Chute and Smart Chute (items fall, fans push them up, hoppers and belts feed them); Andesite and Brass Funnels taking from and putting into the block behind, and on belts and depots as belt funnels; filters in Create's filter slot (a value box) |
| Andesite and Brass Tunnels | A casing over a belt block (it puts a casing on the belt if there is none) that takes the shape of what is beside the belt: straight, T, cross, or a window between tunnels and funnels (the Wrench closes and opens a window). Flaps swing as items pass. The Andesite Tunnel splits one item off a stack to each side output (belts, depots, funnels). The Brass Tunnel takes whole stacks and gives them out by its mode (split, forced split, round robin, forced round robin, prefer nearest, randomize, synchronize inputs) across the group of tunnels side by side, with a filter on each side; an empty hand takes back what the group holds, and goggles list it. The distribution mode is the value box on top, each open side has a filter slot. Played: the Andesite Tunnel and the Brass Tunnel's split |
| Mechanical Arm | Picks up from inputs and puts down into outputs selected by clicking blocks with the arm in hand (within 5 blocks): belts, depots, ejectors, funnels, chutes, basins, Blaze Burners, deployers, millstones, crushing wheels, the upright saw, campfires, Mechanical Crafters, Packagers and Re-Packagers, composter, jukebox and respawn anchor; round robin, forced round robin or prefer-first (its value box); redstone locks it; a record in a jukebox point makes it dance. As in Create, chests and vaults are reached through a funnel. The chosen blocks are outlined, blue to take from and yellow to deposit to, and again for a placed arm looked at with the Wrench. Played with depots and Packagers |
| Storage blocks | Item Vault (merges up to 3 wide and 3 times as long, 20 stacks a block; chutes, funnels and comparators see the whole vault), Creative Crate (endless supply of the item it's clicked with), Smart Observer (lights for a block, an inventory, a belt, a Depot, a tank, the fluid in a pipe, packages on a Chain Conveyor and what a funnel moves, all by its filter), Threshold Switch (reads an inventory, a belt, a Depot, a Weighted Ejector, a tank or a pulley's height; a click opens Create's screen for the two thresholds, items or stacks, and the flip) |

Broad gaps across these modules:

- Tunnels (`native/api/src/machines/tunnel.rs` lists them all): their shape, sides and flaps follow the
  neighbours every 4 ticks rather than on each update, a tunnel closed with the Wrench stays closed, a
  tunnel breaks a few ticks after its belt loses its casing, and there is no item handler (a hopper or
  funnel can't put items into one or take from one), no goggle tooltip, no Display Link source
  and no flap sound. The belt tells clients an item is
  held up at a tunnel (`at_tunnel`) instead of letting them work it out.
- A mod can't list another block's slots, so chutes and funnels read a container's saved items; the Smart Chute
  and Brass Funnel have a filter slot (a value box, see [Settings](Settings.md)).

## Package logistics

The cardboard-box half of Create's logistics update (`content/logistics/box`, `packager`, `packagePort`,
`content/kinetics/chainConveyor`). The stock network (Stock Link, Ticker, Requester, Factory Gauge,
Table Cloths) orders packages from it. Each module's header lists its differences in full.

| Block or item | What it does here | Differences from Create |
|---|---|---|
| Cardboard Package (four sizes), Rare Package (ten) | A box holding up to nine stacks and an address (`create:package_contents`, `create:package_address`, `create:package_order_data`, `create:package_order_context`, saved as registered components). A sneaking click opens it into the inventory; holding the use button charges a throw as a bow does, and letting go throws it; a click on a block sets it down there. Packagers make them: there is no recipe. | A thrown, dropped or set-down package is an entity (`create:package`) that stacks, can be pushed, rides a Seat or a cart, and is picked up with an empty hand. A hit, fire, lava, water or an explosion bursts it, and a mob comes out of a spawn egg in it. Differences: with an item in the main hand a click puts it in a free off hand whatever that item is; the name a name tag gives it isn't shown. |
| Package Filter | Passes a package whose address matches the filter's, by Create's rules (blank takes blank, `*` takes all, otherwise either side is a glob against the other: `*`, `?`, `[a-z]`, `{a,b}`, `{!x}`). Accepted wherever a filter item is. | `/address <text>` (no text clears) sets it too while you hold it. |
| Packager | Redstone (a rising edge, or held: every 10 ticks) packs up to nine stacks of the inventory behind it into a package, addressed by a sign touching it, and slides it out of its tray. The box is its one item slot, so hoppers, funnels, chutes and arms take it and put packages in; a package that arrives is unpacked into the inventory if it fits, else it stays in the slot. A belt that ends at it hands packages in. A package right-clicked on it unpacks; an empty hand takes the held box; the Wrench turns it. | No comparator signal of 15 (a vanilla container reading); the inventory is read from saved data and can't be asked first (chests, barrels, shulker boxes, hoppers, droppers, vaults are checked for room, others take the items for real and drop the rest); the sounds are played by the server. |
| Re-Packager | Takes whole packages out of the inventory behind it: one that is not a piece of an order passes straight out (with the sign's address); the pieces of an order are collected until every link and fragment is there, then poured into fresh boxes in the order asked, split by recipe where the order has crafting information. Put in whole, it takes a package into the inventory. | As the Packager; the order of unordered items in a box can differ (Create's hash map order isn't defined). |
| Chain Conveyor | A kinetic wheel on a shaft along Y (1 su per RPM). Click one with iron chains and then another to join them (32 blocks at most, 2.5 at least, not too steep, 4 chains each; one chain per 2.5 blocks, free in Creative; sneaking clears the selection); joined conveyors turn together (the kinetics core takes the chains as links: `Kind::chain_conveyor`, `solve_with_links`). Packages ride the wheel and the chains, take the chain a routing table says leads to their address, and are caught by a Frogport at its address. Reach for a chain or a wheel with a Wrench in hand to hang from it and ride (look along the chain to take next; sneak to let go), and sneak-click a chain with the Wrench to take it off (the chains come back); sneak-click the conveyor itself to pick it up. A click takes a package off a chain, and a package in hand is hung on where you aim. |  the chain item is `minecraft:iron_chain`; not placeable within one block of another (it comes straight back); positions are saved on change and every 20 ticks, so a reload may set a box back a little. |
| Package Frogport | Holds 18 packages and works a conveyor: click a wheel or a chain with it to choose its place there, then place it within 5 blocks and not above that point (without a choice it attaches to the nearest point; a port with no point, put there by `setblock`, looks every 5 seconds), catches the packages for its address and sends the ones that don't match onto the chain, pushing matching ones into the inventory below and pulling from its own and the one below (a Packager below wakes it). A click opens its screen: the packages, the address over them (click it to type) and whether it also receives packages; its mouth stands open meanwhile. A Clipboard notes the address, goggles go on its head. Hoppers and funnels reach its inventory. | A hopper can take any package out. |
| Factory Gauge | Up to four panels on one face of a block, each on a stock network and each watching one item. An empty hand on a new panel opens the choice of an item; an item in the hand sets it at once. Hold the button on a panel for the amount to keep, in items or stacks. A click opens its settings: the address, the inputs with their amounts, crafting in a Mechanical Crafter's pattern, how long a promise holds, connecting another panel, a Redstone Link or a Display Link, and moving the panel. The panel shows its item, what is stored over what is wanted, a bulb, and the arrows from its inputs. On a Packager it restocks that Packager's inventory. The Wrench bends the arrows and, sneaking, takes a panel off. | `/gauge` does the same in chat; the bulb's glow isn't added as light. |
| Table Cloths (16 colours, three covers) | Lay up to four items out on one. Order at a Stock Ticker with a cloth in hand and place it: it is a shop. Click its price tag with an item, hold for the amount. Buyers click it with an empty hand and give the Shopping List to the keeper: a mob on a Seat or a Blaze Burner beside the ticker, who wears a hat. | The hanging part can't be mined or built against. |
| Postboxes (16 colours) | An 18-package box with an address, its flag up while it holds packages; a click opens its door and the Frogport's screen, a Clipboard notes the address, hoppers and funnels reach it. Click a Track Station with one before you place it, and trains bring and take its mail. | A hopper can take any package out. |
| Cardboard Sword | A sword that never hurts: a hit on a living creature (not a spider, bee, silverfish or endermite) is cancelled and knocks it back along the way you face. | No slowness for the animals it hits, no Knockback enchantment, no sound on a block, tier 0 so it doesn't wear. Unplayed. |
