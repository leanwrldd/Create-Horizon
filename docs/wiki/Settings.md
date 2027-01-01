# Settings

Create's value boxes (the small boxes on a block that you set a filter, a number or an option on) are ported once
for every block (`native/api/src/machines/value_box*.rs`; the boxes of each block, their positions, ranges and
option lists are `native/kinetics/src/rules/value_box*.rs`, ported from `ValueBoxTransform`,
`ValueSettingsBehaviour`, `ValueSettingsInputHandler`, `ValueSettingsScreen`, `ScrollValueBehaviour`,
`ScrollOptionBehaviour` and `FilteringBehaviour` of Create 6.0.10). Look at a block with boxes and its boxes show
(a number, an option's name, a filter's amount); the one under the crosshair is outlined, with its label and a hint
at the bottom of the screen.

- **Filter slot** (Smart Chute, Brass Funnel and Brass Belt Funnel, each open side of a Brass Tunnel, Mechanical Saw
  (the recipe filter), Basin (the recipe filter, on its four sides), Contraption Controls, Deployer, Smart Observer, Threshold Switch, Item Hatch, Smart Fluid Pipe): right-click it with an item to
  set that item as the filter, with an empty hand to clear it. A List or Attribute Filter is taken from your hand
  (survival) and the old one handed back. The filter item is drawn on the slot. Where the block shows an amount (a
  Smart Chute that pulls from an inventory, a Brass Funnel that extracts or pushes) the slot waits to tell a short
  click from a hold: tap it for the above, or click and hold the right button for the amount.
- **Scroll value and option** (Creative Motor's and Rotation Speed Controller's speed, Brass Tunnel's distribution
  method, Mechanical Arm's selection mode): click and hold the right button on the box (a tap does nothing). The
  value board opens: move the pointer along the bar (the mouse wheel steps it, Shift for the marked steps) and let go
  of the button to set it; Escape leaves it as it was. The speed boards have a row for each direction (⟳ and ⟲),
  the filter's amount board has "Up to" and "Exactly".
- **A chassis** shows the range you are picking around it while its board is open.
- **A group of chassis:** hold Ctrl while you let go of the board to set the range of every joined chassis; their boxes and what they take
  along are outlined together while Ctrl is held.
- **Copying settings:** a right click with a Clipboard in hand copies a block's settings (every value, option and filter, a
  brass diode's inversion, a Redstone Link's two frequencies), a left click puts them on another block. Only what both blocks have
  goes over: a motor's speed onto a Rotation Speed Controller, a funnel's filter onto a Deployer. In Survival a List, Attribute or
  Package Filter costs one from your inventory, and the old one comes back. On a placed Clipboard either click adds its
  entries to the one in your hand.
- Sneaking, or being in adventure or spectator mode, leaves a box alone, as in Create. The Wrench on a box does
  nothing; elsewhere on the block it does what it always did.

Differences from Create (a real in-game check of the boxes is still to do):

- The board uses Create's brass-framed `value_settings.png` (imported from the jar at staging, flat rectangles where it is missing) and doesn't fade in; an option is its name, not its icon; the box's
  outline is four lines and its number or name is camera-facing text (Horizon draws no outline texture and no text
  lying on a block). The pointer can't be put on the current value when the board opens (Horizon has no call for
  it): the current value is marked on the bar and stays selected until the pointer moves.
- Create's client cancels the right click while a hold is in progress; here the server takes a click on a box that has
  a board at once and the client says at the release whether it was a short click, or sends the board's setting. A
  synthetic click from the agent tools doesn't start a hold, so a board needs a real mouse. The hit point is worked out
  from the player's eye ray and the block's collision boxes.
- The Brass Funnel has a filter slot only (Create 6.0.10 has no "mode" box on it), the Mechanical Arm one option box
  (the selection mode; no range). A Threshold Switch's thresholds, the Sequenced Gearshift's program and the Display Link's
  configuration are screens, as in Create (below).
- The Creative Motor's speed is saved as `ScrollValue` as Create's; its sign doesn't follow the motor's facing
  (`convertToDirection` is not ported), so the arrows say which way the value turns, not which way the shaft does. An
  older `GeneratedSpeed` is still read.

Keys: **Options > Controls** lists Create's under the mod's name, to bind anew there: "Focus Schematic Overlay" (the Schematic's
tools, Left Alt), "Access Nearby Toolboxes" (Left Alt), "Open Block Rotation Menu" (nothing until you choose a key) and "Ctrl
Modifier" (Left Ctrl, with the schematic items). Hold the rotation menu's key with a Wrench in hand to see every way the block you
look at can stand in a ring: let go or left-click to turn it, right-click to leave it; the wheel goes to its other property.

Create's own screens, ported with its textures: the List, Attribute and Package Filters and the Linked Controller (a right
click with the item, sneaking for the controller), the Sequenced Gearshift and the Display Link (any item but the Wrench), the
Elevator Contact, the Threshold Switch (any item but the Wrench), the Clipboard, the Schedule, the Station, the Stock Ticker and Redstone Requester, the Schematic Table and
Schematicannon (whatever is held), the Schematic And Quill, the Schematic (sneaking) and the Wand of Symmetry. The
clicks and commands below that did the same before still work, but those of the Filters, the Sequenced Gearshift and the Display
Link are gone: a click is what it is in Create.

An address box (Package Filter, Redstone Requester, Factory Gauge, Stock Keeper) offers the addresses on your clipboards: every open
entry that starts with `#`, on a clipboard you carry or one standing within 32 blocks. A Factory Gauge offers the address of the
Frogport on its Packager first. The Schedule offers the stations of the dimension you are in, nearest first. Tab or a click takes
the marked line, the arrow keys and the wheel go through them, Escape puts the list away.

Still stand-ins:

- sneaking with the Wrench picks the block up, as everywhere else;
- an **item** in hand sets what it names (a filter), and an empty hand clears it;
- a **package** takes an address from `/address <text>` with it in the main hand (no text clears it), and so does the
  Package Filter, besides its screen; a Packager reads the text of a sign touching it; a Frogport or Postbox has its address in its
  screen, over the packages; a Chain Conveyor takes iron chains (click one, then another; a sneaking click on a chain with the
  Wrench takes it off);
- the **Creative Worldshaper** has Create's screen (a sneaking right-click); a left-click on a block chooses the block to use.

Clicks that do what a screen also does, or stand in for one:

- **Contraption Controls** (its filter slot): an item in `create:contraption_controlled` (a drill, saw, deployer, funnel,
  door, bell, campfire, dispenser, dropper) right-clicked on the slot sets the filter, an empty hand clears it; the
  Wrench turns the block a quarter turn. A click beside the slot toggles it, as in Create.
- **Schematic And Quill and Schematic:** what Create does with Ctrl, the wheel and its windows works as in Create (see the
  [Schematics](Schematics.md) table); the `/schematic` commands do the same by typing. `/schematic list`,
  `/schematic write <n>` and `/schematicannon status|checklist|play|pause|stop|replace|skip|protect` do what the screens of
  the Schematic Table and the Schematicannon do.
