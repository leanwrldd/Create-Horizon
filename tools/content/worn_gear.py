"""How worn armour looks (module `worn_gear`): the equipment assets the armour items name, and the atlas entries that take
their sheets from Create's jar.

Horizon draws armour from `entity/equipment/<kind>/<name>` sprites; Create 6.0.10 (for 1.21.1) has its sheets at
`textures/models/armor/<name>_layer_<1 or 2>.png`, so each is named for the atlas here. Nothing of Create's is copied.
"""

# The asset's name, and whether it has leggings (Create's netherite set takes vanilla's).
EQUIPMENT = {"copper_diving": False, "netherite_diving": False, "cardboard": True}


def _layers(name, leggings):
    kinds = ["humanoid", "humanoid_leggings"] if leggings else ["humanoid"]
    return {"layers": {kind: [{"texture": f"create:{name}"}] for kind in kinds}}


def _single(resource, sprite):
    return {"type": "minecraft:single", "resource": f"create:{resource}", "sprite": f"create:{sprite}"}


# `minecraft:trim/<material>` are the palettes of 26.3's own `atlases/items.json`.
TRIMS = ["quartz", "iron", "netherite", "redstone", "copper", "gold", "emerald", "diamond", "lapis", "amethyst"]

FILES = {
    **{f"assets/create/equipment/{name}.json": _layers(name, leggings) for name, leggings in EQUIPMENT.items()},
    "assets/minecraft/atlases/blocks.json": {"sources": [
        *(_single(f"models/armor/{name}_layer_1", f"entity/equipment/humanoid/{name}") for name in EQUIPMENT),
        *(_single(f"models/armor/{name}_layer_2", f"entity/equipment/humanoid_leggings/{name}")
          for name, leggings in EQUIPMENT.items() if leggings),
        # `NetheriteBacktankFirstPersonRenderer.BACKTANK_ARMOR_LOCATION`.
        _single("models/armor/netherite_diving_arm", "entity/netherite_diving_arm"),
    ]},
    # The trims on the Cardboard Armour's icons (Create's `atlases/blocks.json`).
    "assets/minecraft/atlases/items.json": {"sources": [{
        "type": "minecraft:paletted_permutations",
        "textures": [f"create:trims/items/card_{piece}_trim" for piece in ("helmet", "chestplate", "leggings", "boots")],
        "palette_key": "minecraft:trim_base",
        "permutations": {trim: f"minecraft:trim/{trim}" for trim in TRIMS},
    }]},
    # `CardboardArmorStealthOverlay.PACKAGE_BLUR_LOCATION`.
    "assets/minecraft/atlases/gui.json": {"sources": [_single("misc/package_blur", "misc/package_blur")]},
}
