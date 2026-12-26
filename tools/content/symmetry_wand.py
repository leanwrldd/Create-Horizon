"""The Wand of Symmetry (module `symmetry_wand`): `create:wand_of_symmetry`.

Create `mc1.21.1/dev` at 4148fd8: `AllItems.WAND_OF_SYMMETRY` (`SymmetryWandItem`: `stacksTo(1)`,
`Rarity.UNCOMMON`, `AssetLookup.itemModelWithPartials`) and its recipe `mechanical_crafting/wand_of_symmetry`
(a `create:mechanical_crafting` recipe, as the Mechanical Crafter reads them). The item model is Create's
`item/wand_of_symmetry` (its bits and core partials, drawn by Create's item renderer, are not drawn here).
Behaviour: `mod/src/machines/symmetry_{wand,screen}.rs` and `rules/symmetry_wand*.rs`.
"""

import math

ITEMS = {
    "wand_of_symmetry": {"template": "minecraft:iron_ingot", "max_stack_size": 1, "rarity": "uncommon"},
}

NAMES = {"item.create.wand_of_symmetry": "Wand Of Symmetry"}

RECIPES = {
    # `recipe/mechanical_crafting/wand_of_symmetry`, as Create's datagen writes it.
    "mechanical_crafting/wand_of_symmetry": {
        "type": "create:mechanical_crafting",
        "accept_mirrored": True,
        "category": "misc",
        "key": {"B": {"tag": "c:ingots/brass"}, "E": {"tag": "c:ender_pearls"}, "G": {"tag": "c:glass_blocks"},
                "O": {"tag": "c:obsidians"}, "P": {"item": "create:precision_mechanism"}},
        "pattern": [" G ", "GEG", " P ", " B ", " O "],
        "result": {"count": 1, "id": "create:wand_of_symmetry"},
    },
}

# NeoForge's `c:ender_pearls` and `c:obsidians` (`c:glass_blocks` is declared by `fan.py`).
TAGS = {
    "c:item/ender_pearls": ["minecraft:ender_pearl"],
    "c:item/obsidians": ["minecraft:obsidian"],
}



def _turned(degrees):
    """The model as `SymmetryWandScreen.renderBlock` shows it, row by row: `applyModelTransform`'s turn about the block's
    middle, then 22.5 degrees back about (0.3, 1, 0) at its corner. Create turns it in the GUI's space, where y points down:
    here y points up, so both turns are mirrored.
    """
    n = math.hypot(0.3, 1.0)
    x, y, a = -0.3 / n, 1.0 / n, math.radians(-22.5)
    c, s, t = math.cos(a), math.sin(a), 1.0 - math.cos(a)
    lean = [[t * x * x + c, t * x * y, s * y], [t * x * y, t * y * y + c, -s * x], [-s * y, s * x, c]]
    b = math.radians(-degrees)
    turn = [[math.cos(b), 0.0, math.sin(b)], [0.0, 1.0, 0.0], [-math.sin(b), 0.0, math.cos(b)]]
    move = [0.5 - 0.5 * sum(row) + 0.5 * row[1] for row in turn]
    move[1] = 0.0
    rows = []
    for row in lean:
        rows += [sum(row[k] * turn[k][j] for k in range(3)) for j in range(3)] + [sum(row[k] * move[k] for k in range(3))]
    return [round(v, 6) + 0.0 for v in rows + [0.0, 0.0, 0.0, 1.0]]


# The mirror in the wand's screen (`rules/symmetry_wand.rs` `icon`): Create's model for each type and orientation.
FILES = {
    f"assets/create/items/symmetry_mirror/{name}_{i}.json": {
        "model": {"type": "minecraft:model", "model": f"create:block/symmetry_effect/{name}", "transformation": _turned(turn)}}
    for name, turns in {"plane": (0, 90), "crossplane": (0, 45), "tripleplane": (0,)}.items()
    for i, turn in enumerate(turns)
}

# `AllCreativeModeTabs`' base tab, after the other gadgets.
TAB = ["wand_of_symmetry"]
