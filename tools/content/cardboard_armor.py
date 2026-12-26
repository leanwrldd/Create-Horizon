"""The Cardboard Armour (module `cardboard_armor`): `create:cardboard_helmet`, `cardboard_chestplate`,
`cardboard_leggings`, `cardboard_boots`.

Create `mc1.21.1/dev` at 4148fd8: `AllItems.CARDBOARD_HELMET` and the rest (`CardboardArmorItem`,
`durability(Type.getDurability(4))`, burn time 1000, the armour tags), `AllArmorMaterials.CARDBOARD` (1 armour each,
enchantability 4, leather's sound, repaired with cardboard), and `recipe/crafting/appliances/cardboard_*`. How it looks
worn is `worn_gear.py`.
"""


def burn(ticks):
    """`ItemBuilder.burnTime(ticks)` (as `materials.py` writes it)."""
    return {"minecraft:cooking_fuel": {
        "burn_time": {"type": "minecraft:div", "left": ticks, "right": {
            "type": "minecraft:conditional", "condition": "minecraft:block/fast_cooking",
            "on_false": "minecraft:cooking/normal_burn_time_reduction_factor",
            "on_true": "minecraft:cooking/fast_burn_time_reduction_factor"}},
        "speed_multiplier": "minecraft:cooking/speed_default"}}


# Slot, vanilla's piece, durability (`ArmorItem.Type`'s unit times 4) and pattern.
_PIECES = {
    "helmet": ("head", 11, ["PPP", "P P"]),
    "chestplate": ("chest", 16, ["P P", "PPP", "PPP"]),
    "leggings": ("legs", 15, ["PPP", "P P", "P P"]),
    "boots": ("feet", 13, ["P P", "P P"]),
}
# `TrimmableArmorModelGenerator`: the icons with a trim on them.
_TRIMS = ["quartz", "iron", "netherite", "redstone", "copper", "gold", "emerald", "diamond", "lapis", "amethyst"]


def _model(name):
    return {"type": "minecraft:model", "model": f"create:item/{name}"}


ITEMS = {
    f"cardboard_{piece}": {
        "template": f"minecraft:iron_{piece}",
        "components": {
            "minecraft:max_damage": unit * 4,
            "minecraft:enchantable": {"value": 4},
            "minecraft:repairable": {"items": "create:cardboard"},
            "minecraft:attribute_modifiers": [
                {"type": "minecraft:armor", "id": f"minecraft:armor.{piece}", "amount": 1.0,
                 "operation": "add_value", "slot": slot}],
            "minecraft:equippable": {"slot": slot, "asset_id": "create:cardboard",
                                     "equip_sound": "minecraft:item.armor.equip_leather"},
            **burn(1000),
        },
    }
    for piece, (slot, unit, _) in _PIECES.items()
}

ITEM_MODELS = {
    f"cardboard_{piece}": {"model": {
        "type": "minecraft:select", "property": "minecraft:trim_material",
        "cases": [{"when": f"minecraft:{trim}", "model": _model(f"cardboard_{piece}_{trim}_trim")} for trim in _TRIMS],
        "fallback": _model(f"cardboard_{piece}"),
    }}
    for piece in _PIECES
}

NAMES = {f"item.create.cardboard_{piece}": f"Cardboard {piece.capitalize()}" for piece in _PIECES}
TAB = [f"cardboard_{piece}" for piece in _PIECES]

RECIPES = {
    f"crafting/appliances/cardboard_{piece}": {
        "type": "minecraft:crafting_shaped", "category": "misc", "pattern": pattern,
        "key": {"P": "create:cardboard"},
        "result": {"id": f"create:cardboard_{piece}", "count": 1},
    }
    for piece, (_, _, pattern) in _PIECES.items()
}

TAGS = {
    f"minecraft:item/{tag}_armor": [f"create:cardboard_{piece}"]
    for tag, piece in (("head", "helmet"), ("chest", "chestplate"), ("leg", "leggings"), ("foot", "boots"))
}
