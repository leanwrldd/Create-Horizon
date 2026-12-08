# Settings

Create's value boxes (the small boxes on a block that you set a filter, a number or an option on) are ported once
for every block (`native/api/src/machines/value_box*.rs`; the boxes of each block, their positions, ranges and
option lists are `native/kinetics/src/rules/value_box*.rs`, ported from `ValueBoxTransform`,
`ValueSettingsBehaviour`, `ValueSettingsInputHandler`, `ValueSettingsScreen`, `ScrollValueBehaviour`,
`ScrollOptionBehaviour` and `FilteringBehaviour` of Create 6.0.10). Look at a block with boxes and its boxes show
(a number, an option's name, a filter's amount); the one under the crosshair is outlined, with its label and a hint
at the bottom of the screen.

- **Filter slot** (Smart Chute, Brass Funnel and Brass Belt Funnel, each open side of a Brass Tunnel, Mechanical Saw
  (the recipe filter), Deployer, Smart Observer, Stockpile Switch, Smart Fluid Pipe): right-click it with an item to
  set that item as the filter, with an empty hand to clear it. A List or Attribute Filter is taken from your hand
  (survival) and the old one handed back. The filter item is drawn on the slot. Where the block shows an amount (a
  Smart Chute that pulls from an inventory, a Brass Funnel that extracts or pushes) the slot waits to tell a short
  click from a hold: tap it for the above, or click and hold the right button for the amount.
- **Scroll value and option** (Creative Motor's and Rotation Speed Controller's speed, Brass Tunnel's distribution
  method, Mechanical Arm's selection mode): click and hold the right button on the box (a tap does nothing). The
  value board opens: move the pointer along the bar (the mouse wheel steps it, Shift for the marked steps) and let go
  of the button to set it; Escape leaves it as it was. The speed boards have a row for each direction (⟳ and ⟲),
  the filter's amount board has "Up to" and "Exactly".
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
- No clipboard copy of settings and no Ctrl bulk edit (`BulkScrollValueBehaviour`).
- The Brass Funnel has a filter slot only (Create 6.0.10 has no "mode" box on it), the Mechanical Arm one option box
  (the selection mode; no range), and a Stockpile Switch's thresholds, the Sequenced Gearshift's program and the
  Display Link's configuration are screens in Create, not value boxes: they keep the stand-ins below.
- The Creative Motor's speed is saved as `ScrollValue` as Create's; its sign doesn't follow the motor's facing
  (`convertToDirection` is not ported), so the arrows say which way the value turns, not which way the shaft does. An
  older `GeneratedSpeed` is still read.

Still stand-ins (no value box ported yet), written the same way for each:

- the **Wrench** on the block steps the number (the chassis' range, 1 to 16 and round) or toggles the option
  (the windmill's direction), and the new value is shown on the action bar;
- sneaking with the Wrench picks the block up, as everywhere else;
- an **item** in hand sets what it names (a filter), and an empty hand clears it;
- **Filter items** (`create:filter`, `create:attribute_filter`) have no screen. With the filter in the main hand,
  on a block that takes no filter or in the air: with a reference item in the other hand, a List Filter adds that
  item (or removes it if it is in the list; 18 at most) and an Attribute Filter adds the first attribute of that
  item it doesn't have yet (sneaking adds the opposite, "is not ..."); with the other hand empty, a click cycles
  the mode (List: allow, allow with data, deny, deny with data; Attribute: any, all, deny) and sneaking clears it.
  The filter is shown on the action bar and its lines under its name;
- the **Package Filter** (and any package) takes its address from `/address <text>` with it in the main hand (no
  text clears it); a Packager reads the text of a sign touching it; a Frogport or Postbox takes the name of a renamed
  Name Tag used on it; a Chain Conveyor takes iron chains (click one, then another; the Wrench the same way takes a
  chain off);
- the **Crafting Blueprint** is set by a sneaking click with the item to craft, and the **Creative Worldshaper**
  by sneaking right-clicks (empty off hand: brush, Wrench: tool, stick: size, paper: placement) and a left-click
  on the block to use;
- the **Wand of Symmetry** (its screen, `SymmetryWandScreen`): sneaking with it in the main hand and clicking a block
  or the air steps the mirror type (mirror once, rectangular, octagonal, at the same place); with a Wrench in the
  other hand it steps the orientation (along Z/X for the plane, orthogonal/diagonal for the cross). The action bar
  shows the mirror: `Mirror Once (Along Z) at 10 64 10`. A plain right-click on a block puts the mirror beside it;
  one in the air switches it off;

Where Create's screen or a value box not yet ported had more to set than one click can:

- **Sequenced Gearshift** (its screen, `SequencedGearshiftScreen`): an empty hand clicked on the block moves a
  cursor over the program's fields (a sneaking one moves it back) and shows the program on the action bar with the
  field in brackets: `1: Turn by angle [90°] ->  2: End`. A slot has a type (turn by angle, turn to move a piston or
  pulley or gantry, delay, await a pulse, end), a value (angle in steps of 45, up to 360; distance 1 to 128 in steps;
  delay 10 to 600 ticks in steps) and a speed (`>>` double forwards, `->`, `<-`, `<<`). The Wrench steps the field under
  the cursor: forward on a face pointing the positive way (up, south, east), back on a face pointing the negative way
  (down, north, west). Slots after the first `End` are skipped; change an `End` to something else to add an
  instruction (five at most). Editing stops a running sequence, as saving the screen does.
- **Contraption Controls** (its filter slot): an item in `create:contraption_controlled` (a drill, saw, deployer, funnel,
  door, bell, campfire, dispenser, dropper) right-clicked on it sets the filter; a sneaking empty hand clears it; the
  Wrench turns it a quarter turn. A plain click toggles it, as in Create.
- **Schematic And Quill, Schematic, Schematic Table and Schematicannon** (their name screen, tool belt, upload screen and
  cannon screen): see the [Schematics](Schematics.md) table. In short: three clicks with the Quill save a box (`/schematic save
  <name>` to name it, `/schematic expand <n>` to resize); a Schematic is positioned by right-clicking a block and turned
  by sneak-right-clicking or `/schematic rotate|flip|move|undeploy|info|print`; the table is its menu plus
  `/schematic list` and `/schematic write <n>`; the cannon is its menu, the Wrench (play and pause) and
  `/schematicannon status|checklist|play|pause|stop|replace|skip|protect`.
