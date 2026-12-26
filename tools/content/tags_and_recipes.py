"""Tags of Create's data (MIT) that belong to no one machine, the last recipes, and the damage types nothing else declares.

Left out: entries of other mods, tags of entity types Horizon has no way to add (Create's contraptions), and
`create:ignore_seat`, which only names a tag of NeoForge's. Horizon refuses the whole package for one tag it can't
resolve: run `python tools/check_tags.py` after a change.
"""


def _if_there(*ids):
    """Entries that don't spoil the tag they join when Horizon doesn't know them yet: it reads the damage tags once before the
    mod's damage types are in, and has no flowing fluids of its own."""
    return [{"id": name, "required": False} for name in ids]


TAGS = {
    "c:item/buckets": ["create:honey_bucket", "create:chocolate_bucket"],
    "c:item/buckets/chocolate": ["create:chocolate_bucket"],
    "c:item/tools/wrench": ["create:wrench"],
    "create:block/brittle": [
        "create:hand_crank", "create:rope", "create:pulley_magnet", "create:peculiar_bell", "create:haunted_bell",
        "minecraft:bell", "minecraft:cocoa", "minecraft:flower_pot", "minecraft:moss_carpet",
        "minecraft:bamboo_sapling", "minecraft:big_dripleaf", "minecraft:vine", "minecraft:twisting_vines_plant",
        "minecraft:twisting_vines", "minecraft:weeping_vines_plant", "minecraft:weeping_vines", "minecraft:cake",
        "#create:corals", "#minecraft:cave_vines", "#minecraft:banners", "#minecraft:beds", "#minecraft:doors",
    ],
    "create:block/chest_mounted_storage": ["minecraft:chest", "minecraft:trapped_chest"],
    "create:block/copycat_allow": ["minecraft:barrel"],
    "create:block/copycat_deny": ["#minecraft:cauldrons", "#minecraft:saplings", "#minecraft:climbable"],
    "create:block/corals": [
        "minecraft:dead_tube_coral", "minecraft:dead_brain_coral", "minecraft:dead_bubble_coral",
        "minecraft:dead_fire_coral", "minecraft:dead_horn_coral", "minecraft:tube_coral", "minecraft:brain_coral",
        "minecraft:bubble_coral", "minecraft:fire_coral", "minecraft:horn_coral", "minecraft:dead_tube_coral_fan",
        "minecraft:dead_brain_coral_fan", "minecraft:dead_bubble_coral_fan", "minecraft:dead_fire_coral_fan",
        "minecraft:dead_horn_coral_fan", "minecraft:tube_coral_fan", "minecraft:brain_coral_fan",
        "minecraft:bubble_coral_fan", "minecraft:fire_coral_fan", "minecraft:horn_coral_fan",
        "minecraft:dead_tube_coral_wall_fan", "minecraft:dead_brain_coral_wall_fan",
        "minecraft:dead_bubble_coral_wall_fan", "minecraft:dead_fire_coral_wall_fan",
        "minecraft:dead_horn_coral_wall_fan", "minecraft:tube_coral_wall_fan", "minecraft:brain_coral_wall_fan",
        "minecraft:bubble_coral_wall_fan", "minecraft:fire_coral_wall_fan", "minecraft:horn_coral_wall_fan",
    ],
    "create:block/movable_empty_collider": [
        "minecraft:cobweb", "minecraft:powder_snow", "minecraft:tripwire", "minecraft:tripwire_hook",
        "minecraft:bamboo_sapling", "minecraft:vine", "minecraft:twisting_vines_plant", "minecraft:twisting_vines",
        "minecraft:weeping_vines_plant", "minecraft:weeping_vines", "#create:corals", "#minecraft:cave_vines",
        "#minecraft:fence_gates", "#minecraft:banners",
    ],
    "create:block/safe_nbt": [
        "create:creative_motor", "create:creative_fluid_tank", "create:mechanical_piston",
        "create:sticky_mechanical_piston", "create:windmill_bearing", "create:mechanical_bearing",
        "create:clockwork_bearing", "create:rope_pulley", "create:linear_chassis",
        "create:secondary_linear_chassis", "create:radial_chassis", "create:sequenced_gearshift",
        "create:rotation_speed_controller", "create:andesite_funnel", "create:andesite_belt_funnel",
        "create:brass_funnel", "create:brass_belt_funnel", "create:clipboard", "#minecraft:banners",
        "#minecraft:all_signs",
    ],
    "create:block/simple_mounted_storage": [
        "minecraft:barrel", "minecraft:shulker_box", "minecraft:white_shulker_box", "minecraft:orange_shulker_box",
        "minecraft:magenta_shulker_box", "minecraft:light_blue_shulker_box", "minecraft:yellow_shulker_box",
        "minecraft:lime_shulker_box", "minecraft:pink_shulker_box", "minecraft:gray_shulker_box",
        "minecraft:light_gray_shulker_box", "minecraft:cyan_shulker_box", "minecraft:purple_shulker_box",
        "minecraft:blue_shulker_box", "minecraft:brown_shulker_box", "minecraft:green_shulker_box",
        "minecraft:red_shulker_box", "minecraft:black_shulker_box",
    ],
    "create:block/single_block_inventories": [
        "minecraft:shulker_box", "minecraft:white_shulker_box", "minecraft:orange_shulker_box",
        "minecraft:magenta_shulker_box", "minecraft:light_blue_shulker_box", "minecraft:yellow_shulker_box",
        "minecraft:lime_shulker_box", "minecraft:pink_shulker_box", "minecraft:gray_shulker_box",
        "minecraft:light_gray_shulker_box", "minecraft:cyan_shulker_box", "minecraft:purple_shulker_box",
        "minecraft:blue_shulker_box", "minecraft:brown_shulker_box", "minecraft:green_shulker_box",
        "minecraft:red_shulker_box", "minecraft:black_shulker_box", "minecraft:hopper", "minecraft:dispenser",
        "minecraft:dropper", "minecraft:chiseled_bookshelf", "minecraft:jukebox", "minecraft:barrel",
    ],
    "create:block/windmill_sails": ["#minecraft:wool"],
    "create:block/wrench_pickup": [
        "minecraft:redstone_wire", "minecraft:redstone_torch", "minecraft:repeater", "minecraft:lever",
        "minecraft:redstone_lamp", "minecraft:comparator", "minecraft:observer", "minecraft:redstone_wall_torch",
        "minecraft:piston", "minecraft:sticky_piston", "minecraft:tripwire", "minecraft:tripwire_hook",
        "minecraft:daylight_detector", "minecraft:target", "minecraft:hopper", "#minecraft:buttons",
        "#minecraft:pressure_plates", "#minecraft:rails",
    ],
    "create:entity_type/blaze_burner_capturable": ["minecraft:blaze"],
    "create:fluid/bottomless/allow": ["minecraft:water", "minecraft:lava"],
    "create:fluid/fan_processing_catalysts/blasting": ["minecraft:lava", *_if_there("minecraft:flowing_lava")],
    "create:fluid/fan_processing_catalysts/splashing": ["minecraft:water", *_if_there("minecraft:flowing_water")],
    "create:item/chain_rideable": ["#c:tools/wrench"],
    "create:item/contraption_controlled": ["create:peculiar_bell", "create:haunted_bell"],
    "create:item/deployable_drink": ["minecraft:milk_bucket", "minecraft:potion"],
    "minecraft:block/combination_step_sound_blocks": [
        "create:white_table_cloth", "create:orange_table_cloth", "create:magenta_table_cloth",
        "create:light_blue_table_cloth", "create:yellow_table_cloth", "create:lime_table_cloth",
        "create:pink_table_cloth", "create:gray_table_cloth", "create:light_gray_table_cloth",
        "create:cyan_table_cloth", "create:purple_table_cloth", "create:blue_table_cloth",
        "create:brown_table_cloth", "create:green_table_cloth", "create:red_table_cloth",
        "create:black_table_cloth",
    ],
    "minecraft:block/inside_step_sound_blocks": [
        "create:andesite_table_cloth", "create:brass_table_cloth", "create:copper_table_cloth",
    ],
    "minecraft:block/stairs": [
        "create:cut_granite_stairs", "create:polished_cut_granite_stairs", "create:cut_granite_brick_stairs",
        "create:small_granite_brick_stairs", "create:cut_diorite_stairs", "create:polished_cut_diorite_stairs",
        "create:cut_diorite_brick_stairs", "create:small_diorite_brick_stairs", "create:cut_andesite_stairs",
        "create:polished_cut_andesite_stairs", "create:cut_andesite_brick_stairs",
        "create:small_andesite_brick_stairs", "create:cut_calcite_stairs", "create:polished_cut_calcite_stairs",
        "create:cut_calcite_brick_stairs", "create:small_calcite_brick_stairs", "create:cut_dripstone_stairs",
        "create:polished_cut_dripstone_stairs", "create:cut_dripstone_brick_stairs",
        "create:small_dripstone_brick_stairs", "create:cut_deepslate_stairs",
        "create:polished_cut_deepslate_stairs", "create:cut_deepslate_brick_stairs",
        "create:small_deepslate_brick_stairs", "create:cut_tuff_stairs", "create:polished_cut_tuff_stairs",
        "create:cut_tuff_brick_stairs", "create:small_tuff_brick_stairs", "create:cut_asurine_stairs",
        "create:polished_cut_asurine_stairs", "create:cut_asurine_brick_stairs",
        "create:small_asurine_brick_stairs", "create:cut_crimsite_stairs", "create:polished_cut_crimsite_stairs",
        "create:cut_crimsite_brick_stairs", "create:small_crimsite_brick_stairs", "create:cut_limestone_stairs",
        "create:polished_cut_limestone_stairs", "create:cut_limestone_brick_stairs",
        "create:small_limestone_brick_stairs", "create:cut_ochrum_stairs", "create:polished_cut_ochrum_stairs",
        "create:cut_ochrum_brick_stairs", "create:small_ochrum_brick_stairs", "create:cut_scoria_stairs",
        "create:polished_cut_scoria_stairs", "create:cut_scoria_brick_stairs", "create:small_scoria_brick_stairs",
        "create:cut_scorchia_stairs", "create:polished_cut_scorchia_stairs", "create:cut_scorchia_brick_stairs",
        "create:small_scorchia_brick_stairs", "create:cut_veridium_stairs", "create:polished_cut_veridium_stairs",
        "create:cut_veridium_brick_stairs", "create:small_veridium_brick_stairs",
    ],
    "minecraft:damage_type/bypasses_armor": _if_there(
        "create:crush", "create:fan_fire", "create:fan_lava", "create:mechanical_drill", "create:mechanical_saw",
    ),
    "minecraft:damage_type/is_explosion": _if_there("create:cuckoo_surprise"),
    "minecraft:damage_type/is_fire": _if_there("create:fan_fire", "create:fan_lava"),
    "minecraft:item/stairs": [
        "create:cut_granite_stairs", "create:polished_cut_granite_stairs", "create:cut_granite_brick_stairs",
        "create:small_granite_brick_stairs", "create:cut_diorite_stairs", "create:polished_cut_diorite_stairs",
        "create:cut_diorite_brick_stairs", "create:small_diorite_brick_stairs", "create:cut_andesite_stairs",
        "create:polished_cut_andesite_stairs", "create:cut_andesite_brick_stairs",
        "create:small_andesite_brick_stairs", "create:cut_calcite_stairs", "create:polished_cut_calcite_stairs",
        "create:cut_calcite_brick_stairs", "create:small_calcite_brick_stairs", "create:cut_dripstone_stairs",
        "create:polished_cut_dripstone_stairs", "create:cut_dripstone_brick_stairs",
        "create:small_dripstone_brick_stairs", "create:cut_deepslate_stairs",
        "create:polished_cut_deepslate_stairs", "create:cut_deepslate_brick_stairs",
        "create:small_deepslate_brick_stairs", "create:cut_tuff_stairs", "create:polished_cut_tuff_stairs",
        "create:cut_tuff_brick_stairs", "create:small_tuff_brick_stairs", "create:cut_asurine_stairs",
        "create:polished_cut_asurine_stairs", "create:cut_asurine_brick_stairs",
        "create:small_asurine_brick_stairs", "create:cut_crimsite_stairs", "create:polished_cut_crimsite_stairs",
        "create:cut_crimsite_brick_stairs", "create:small_crimsite_brick_stairs", "create:cut_limestone_stairs",
        "create:polished_cut_limestone_stairs", "create:cut_limestone_brick_stairs",
        "create:small_limestone_brick_stairs", "create:cut_ochrum_stairs", "create:polished_cut_ochrum_stairs",
        "create:cut_ochrum_brick_stairs", "create:small_ochrum_brick_stairs", "create:cut_scoria_stairs",
        "create:polished_cut_scoria_stairs", "create:cut_scoria_brick_stairs", "create:small_scoria_brick_stairs",
        "create:cut_scorchia_stairs", "create:polished_cut_scorchia_stairs", "create:cut_scorchia_brick_stairs",
        "create:small_scorchia_brick_stairs", "create:cut_veridium_stairs", "create:polished_cut_veridium_stairs",
        "create:cut_veridium_brick_stairs", "create:small_veridium_brick_stairs",
    ],
}

RECIPES = {
    "crafting/appliances/tree_fertilizer": {
        "type": "minecraft:crafting_shapeless", "category": "misc",
        "ingredients": ["#minecraft:small_flowers", "#minecraft:small_flowers",
                        [f"minecraft:{coral}_coral" for coral in ("horn", "brain", "tube", "bubble", "fire")],
                        "minecraft:bone_meal"],
        "result": {"id": "create:tree_fertilizer", "count": 2},
    },
    "crafting/kinetics/large_cogwheel_from_little": {
        "type": "minecraft:crafting_shapeless", "category": "misc",
        "ingredients": ["create:cogwheel", "#minecraft:planks"],
        "result": {"id": "create:large_cogwheel", "count": 1},
    },
    **{
        f"crafting/appliances/netherite_diving_{piece}_from_netherite": {
            "type": "minecraft:smithing_transform",
            "template": "minecraft:netherite_upgrade_smithing_template",
            "base": f"minecraft:netherite_{piece}",
            "addition": f"create:copper_diving_{piece}",
            "result": {"id": f"create:netherite_diving_{piece}"},
        }
        for piece in ("boots", "helmet")
    },
    # `ItemCopyingRecipe`: the glue's own kind of recipe (`machines/item_copying.rs`).
    "crafting/curiosities/item_copying": {"type": "create:item_copying", "category": "misc"},
}

NAMES = {
    "death.attack.create.cuckoo_surprise": "%1$s was blown up by a Cuckoo Clock",
    "death.attack.create.run_over": "%1$s was hit by a Train",
}

FILES = {
    # The diving gear is armour that no trim fits.
    "data/minecraft/tags/item/trimmable_armor.json": {
        "values": [],
        "remove": [f"create:{metal}_{piece}" for metal in ("copper", "netherite")
                   for piece in ("diving_boots", "backtank", "diving_helmet")],
    },
    "data/create/damage_type/cuckoo_surprise.json": {
        "exhaustion": 0.1, "message_id": "create.cuckoo_surprise", "scaling": "always"},
    "data/create/damage_type/run_over.json": {
        "exhaustion": 0.0, "message_id": "create.run_over", "scaling": "when_caused_by_living_non_player"},
}
