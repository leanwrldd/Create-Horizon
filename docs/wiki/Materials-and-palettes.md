# Materials and palettes

How far each module has been tried in game is on [Status](Status.md).

| Module | What it adds |
|---|---|
| Materials | 44 items (ingots, sheets, nuggets, crushed ores, foods, Precision Mechanism...), zinc ore and striated ores (tilted layers of Create's stones, in the overworld and the Nether) with world generation, storage blocks, the five casings |
| Building blocks | 364 blocks: metal ladders, bars and scaffolding, five doors that slide or fold open in pairs (by hand, by redstone, on trains and in elevators), copper shingles and tiles, glass and windows, 14 stone types in every pattern |
| Girders, Seats, Copycats | Metal Girders that join into beams and poles (placed, extended, toggled with the Wrench, `update_shape`), the Metal Girder Encased Shaft that carries rotation, 16 Seats a player sits on (a marker entity and `/ride`; a dye recolours), Copycat Step and Panel that take a block as their look (cropped to the shape as in Create, with see-through glass, bars and joined textures) and behave like it: light, sounds, digging time, blast resistance, falls, slipperiness, pick-block, sails, fans and enchanting power. The Copycats were played; each module's header lists its differences |

Broad gaps across these modules:

- A sliding door that is put on a structure in the moment it shuts keeps an open door's collision until it is opened again.
