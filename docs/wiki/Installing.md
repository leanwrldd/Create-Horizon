# Installing (test builds)

Test builds are on the [Releases](https://github.com/leanwrldd/Create-Horizon/releases) page. You need the
[Horizon Launcher](https://playhorizon.dev), signed in with an account that owns Minecraft: Java Edition. Download
the installer from the release and run it. On Windows, `install.ps1`:

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

On macOS or Linux, `install.sh`, in a terminal:

```sh
sh install.sh
```

It finds the launcher's program by itself (on the PATH, or inside the app in Applications on macOS); if it can't, pass
it with `--launcher PATH`.

It makes an instance of its own (`create-test`) on the Horizon nightly the build is for, installs the mod and has the
launcher compile it. The first time you play, the launcher asks to download Create's original jar
(`create-1.21.1-6.0.10.jar`, about 19 MB) from Modrinth: say yes. Create's models, textures and sounds come from that
jar, since they are All Rights Reserved and the mod doesn't carry them. From the command line, `play` takes
`--allow-jar-downloads` for the same. The mod is Rust source, so it's compiled on your computer: the first build downloads Rust and
takes about 20 to 30 minutes. It's a native mod, unsandboxed: it runs with your rights. The source is this
repository.

Or by hand. The mod is made for `nightly-2026-12-23-fe2aeab`. Since `v0.1.0-beta7` it no longer changes the game's own
code, so a later Horizon should build it too, but that nightly is the one it's tested on. Releases up to `v0.1.0-beta6`
build only on the exact Horizon they were made for. Put an instance on that nightly first:

```sh
horizon-launcher install nightly-2026-12-23-fe2aeab
horizon-launcher prepare --version nightly-2026-12-23-fe2aeab
horizon-launcher instance create create-test
horizon-launcher instance version create-test nightly-2026-12-23-fe2aeab
horizon-launcher mods add-github https://github.com/leanwrldd/Create-Horizon/releases/tag/<tag> --instance create-test --trust-native-code
horizon-launcher native-build --instance create-test --version nightly-2026-12-23-fe2aeab --trust-native-code
```

**The mod's id is `create_rs` since 0.1.6 (beta3).** It was `create` up to beta2. The id changed because Horizon's registry
keeps `create` for an earlier, archived port. Blocks and items are still `create:...`, and worlds saved with beta1
or beta2 open without asking about a missing mod. When you install by hand over an earlier beta, remove its
`create.hmod` from the instance's `horizon-native-mods` folder first. Otherwise both copies claim Create's namespace
and the game keeps only one. The installers do this for you.

Keep it away from worlds you care about: a world opened without the mod loses its Create blocks. Report bugs with
the [bug form](https://github.com/leanwrldd/Create-Horizon/issues/new/choose); each release lists what to test.
