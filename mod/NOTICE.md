# Notices

## Create

This mod is a Rust rewrite of [Create](https://github.com/Creators-of-Create/Create) for Horizon, by
leanwrldd. It is not made or endorsed by the Create Team.

Create is by the Create Team / the Creators of Create. Its licence is in two parts:

- **Code: MIT.** Create's gameplay rules are ported from its MIT-licensed source. This mod's code is MIT as well,
  under `LICENSE` beside this file, which keeps Create's copyright line.
- **Assets: All Rights Reserved.** Create's own assets are the files under `src/main/resources/assets/` in Create's
  repository: models, textures, sounds, block states and language text. The copies under `assets/create/` in this
  package are Copyright (c) The Create Team / The Creators of Create, All Rights Reserved. Don't copy or
  redistribute them separately from this mod.

Create's data files (recipes, loot tables, tags) are under its MIT code licence.

## Libraries

- [Horizon](https://gitlab.com/horizon-rust/horizon)'s mod SDK (`horizon-mod-api`): LGPL-3.0-or-later. It isn't in this
  package. The launcher fetches the SDK for the pinned game build and compiles the mod against it.
- [flate2](https://github.com/rust-lang/flate2-rs) 1.1.10: MIT OR Apache-2.0.
- [zlib-rs](https://github.com/trifectatechfoundation/zlib-rs) 0.6.8: Zlib.
- [crc32fast](https://github.com/srijs/rust-crc32fast) 1.5.2: MIT OR Apache-2.0.
- [cfg-if](https://github.com/rust-lang/cfg-if) 1.0.5: MIT OR Apache-2.0.

Minecraft is a trademark of Mojang Synergies AB. This mod contains no Minecraft, Mojang or Microsoft code or assets.
Horizon players use their own copy of the game.

## Oracle (not shipped)

`oracle/` holds the parity harness for Create 6.0.10: `run.py`, a NeoForge probe under `oracle/probe`, its checked
results under `oracle/results`, and the scenarios. It is a development tool and is not in the package. The Create JAR
is downloaded outside the repository and is never committed. `inventory.json`, `stress.tsv` and `scenarios.tsv` are
numbers and ids observed from Create; they contain no Create assets.
