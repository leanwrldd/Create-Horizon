"""The Potato Cannon (module `potato_cannon`): `create:potato_cannon`.

Create `mc1.21.1/dev` at 4148fd8: `AllItems.POTATO_CANNON` (`PotatoCannonItem`, `durability(100)`), the damage
type `data/create/damage_type/potato_cannon.json`, and `recipe/mechanical_crafting/potato_cannon` (as the
Mechanical Crafter reads them). The 24 ammunition types of `data/create/create/potato_projectile/type/` are
in `native/kinetics/src/rules/potato_cannon.rs`; the behaviour is `native/api/src/machines/potato_cannon.rs`.
"""

ITEMS = {
    "potato_cannon": {
        "template": "minecraft:iron_ingot", "max_stack_size": 1,
        # `PotatoCannonItem.getEnchantmentValue` is 1.
        "components": {"minecraft:max_damage": 100, "minecraft:damage": 0, "minecraft:enchantable": {"value": 1}},
    },
}

NAMES = {
    "item.create.potato_cannon": "Potato Cannon",
    "death.attack.create.potato_cannon": "%1$s was hit by a flying snack",
    "death.attack.create.potato_cannon.player": "%1$s was hit by a flying snack fired by %2$s",
}

RECIPES = {
    # `recipe/mechanical_crafting/potato_cannon`, as Create's datagen writes it.
    "mechanical_crafting/potato_cannon": {
        "type": "create:mechanical_crafting",
        "accept_mirrored": True,
        "category": "misc",
        "key": {"C": {"tag": "c:ingots/copper"}, "L": {"item": "create:andesite_alloy"},
                "R": {"item": "create:precision_mechanism"}, "S": {"item": "create:fluid_pipe"}},
        "pattern": ["LRSSS", "CC "],
        "result": {"count": 1, "id": "create:potato_cannon"},
    },
}

# Create's tags, and `AllEnchantments.POTATO_RECOVERY` (its `ammo_use` effect matches no item, so it's left out: the cannon
# reads the level itself).
TAGS = {
    "c:item/enchantables": ["create:potato_cannon"],
    "minecraft:item/enchantable/bow": ["create:potato_cannon"],
    "minecraft:item/enchantable/durability": ["create:potato_cannon"],
    # Optional, because the game also reads vanilla's tags before it knows the mod's enchantments, and one missing entry
    # would drop the whole tag.
    "minecraft:enchantment/in_enchanting_table": [{"id": "create:potato_recovery", "required": False}],
    "minecraft:enchantment/non_treasure": [{"id": "create:potato_recovery", "required": False}],
}

# `data/create/damage_type/potato_cannon.json`, `enchantment/potato_recovery.json`, and the shot's entity type
# (`AllEntityTypes.POTATO_PROJECTILE`: a thrown thing here, whose look and flight are `machines/potato_projectile.rs`).
FILES = {
    "data/create/enchantment/potato_recovery.json": {
        "anvil_cost": 1,
        "description": {
            "translate": "enchantment.create.potato_recovery"
        },
        "max_cost": {
            "base": 45,
            "per_level_above_first": 15
        },
        "max_level": 3,
        "min_cost": {
            "base": 15,
            "per_level_above_first": 15
        },
        "slots": [
            "mainhand"
        ],
        "supported_items": "create:potato_cannon",
        "weight": 10
    },
    "data/create/horizon/entity_type/potato_projectile.json": {
        "template": "minecraft:snowball", "item": "create:incomplete_track"},
    "data/create/damage_type/potato_cannon.json": {
        "exhaustion": 0.0, "message_id": "create.potato_cannon", "scaling": "when_caused_by_living_non_player"},
}

TAB = ["potato_cannon"]
