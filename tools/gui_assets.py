"""Copy Create's GUI sheets from the player's own jar into the staged package.

The mod's screens (the Train Station and Assembly windows, the value settings board; `mod/src/machines/gui_draw.rs`) draw
pieces of these sheets exactly as Create's `AllGuiTextures` does, and fall back to flat rectangles when a sheet is missing. The
files are Create's art: they are read from the jar into `target/package/assets/create/textures/gui/` at staging and are never
committed.

`SHEETS` must list every sheet `mod/src/kinetics/src/rules/gui_textures.rs` names (`tools/test_gui_assets.py` checks it).
"""

from zipfile import ZipFile

SHEETS = (
    "schedule_2",
    "assemble",
    "widgets",
    "icons",
    "value_settings",
    "clipboard",
    "schematics",
    "schematics_2",
    "toolbox",
    "stock_keeper",
    "stock_keeper_categories",
    "requester",
    "schedule",
    "display_link",
)
# The item screens (filters, Linked Controller), the Sequenced Gearshift and the schedule editor's inventory: `rules/gui_textures_screens.rs`.
SCREEN_SHEETS = ("filters", "filters_2", "player_inventory", "curiosities_2", "sequencer")
SHEETS += SCREEN_SHEETS


def import_gui(jar: ZipFile, dest):
    """Writes each sheet to `<dest>/assets/create/textures/gui/<name>.png`; returns the names copied."""
    out = dest / "assets/create/textures/gui"
    out.mkdir(parents=True, exist_ok=True)
    copied = []
    for name in SHEETS:
        (out / f"{name}.png").write_bytes(jar.read(f"assets/create/textures/gui/{name}.png"))
        copied.append(name)
    return copied
