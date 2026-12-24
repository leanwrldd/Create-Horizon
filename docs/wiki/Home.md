# Create for Horizon, in Rust

A from-scratch Rust rewrite of [Create](https://github.com/Creators-of-Create/Create) for
[Horizon](https://github.com/horizon-rust/horizon), the Rust reimplementation of Minecraft: Java Edition 26.4.1.
Horizon has no Java runtime, so Create's jar cannot run there; this ports its rules to Horizon's native mod API.

It is written on Horizon's **trait API** (named hook points with versioned contracts), not on source mixins, so it
is not pinned to one Horizon commit.

## Pages

- [Installing](Installing.md): test builds, the installer, installing by hand
- [Status](Status.md): progress, what was tried in game, what isn't done
- [Kinetics](Kinetics.md): the kinetics core and the machines
- [Logistics](Logistics.md): depot, belts, chutes, funnels, tunnels, arm, vaults, packages
- [Fluids](Fluids.md): tanks, pipes, pumps, hose pulley, spout, item drain, valves
- [Contraptions](Contraptions.md): pistons, bearings, chassis, glue, pulleys, gantries, actors, carts
- [Trains](Trains.md)
- [Redstone and displays](Redstone-and-displays.md): redstone parts, Display Link, Display Board, Nixie Tubes
- [Curiosities](Curiosities.md): goggles, equipment and small leftovers
- [Materials and palettes](Materials-and-palettes.md): materials, building blocks, girders, seats, copycats
- [Schematics](Schematics.md)
- [Settings](Settings.md): value boxes and the click stand-ins for Create's screens
- [Ponder](Ponder.md)
- [Building from source](Building-from-source.md): layout, build and test
- [Licence and credit](Licence-and-credit.md)
